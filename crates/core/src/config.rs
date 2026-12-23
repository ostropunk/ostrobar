//! The config. It is the bar's defaults, from `config.default.json`, with the user's `config.json` over them.
//!
//! A value in the user's file replaces the default. An object, such as "look" or "units", is merged key by
//! key, but the rows in "bar" and "monitors" are always replaced as a whole. If the user's file is broken by
//! an edit, the bar keeps what it read before.

use crate::{
    Object,
    layout::{self, Bar, Pill},
    problem::{Problem, Say},
    text::{self, Mistake},
};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};

/// Where the config that the bar uses comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// Only the defaults, because the user has no config.
    #[default]
    Defaults,
    Yours,
    /// The user's config as it was when it last worked, because the file was broken when the bar started.
    LastGood,
}

/// The text of each file. It is empty if the file doesn't exist.
#[derive(Debug, Clone, Copy, Default)]
pub struct Texts<'a> {
    pub defaults: &'a str,
    pub yours: &'a str,
    pub last_good: &'a str,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    defaults: Object,
    yours: Object,
    data: Object,
    source: Source,
    /// Whether the user's file is broken now, so that what was read before is still used.
    stale: bool,
    problems: Vec<Problem>,
    default_path: PathBuf,
    path: PathBuf,
}

/// Settings that the default config only has in a comment, with the kind of value each one takes.
const ALSO: [(&str, &str); 4] =
    [("automations", "list"), ("automationsOn", "boolean"), ("monitors", "object"), ("home", "object")];

impl Config {
    pub fn new(default_path: &Path, path: &Path) -> Self {
        Self { default_path: default_path.into(), path: path.into(), ..Self::default() }
    }

    /// Reads the config again, when the bar starts and when a file has changed.
    pub fn read(&mut self, texts: Texts) {
        self.problems.clear();
        match object(texts.defaults) {
            Ok(defaults) => self.defaults = defaults,
            Err(m) => self.problems.push(Problem {
                fixes: Vec::new(),
                key: "problem.defaults_damaged",
                values: vec![("line", m.line.into())],
                file: self.default_path.clone(),
                line: Some(m.line),
            }),
        }
        self.stale = false;
        if texts.yours.trim().is_empty() {
            self.yours = Object::new();
            self.source = Source::Defaults;
        } else {
            match object(texts.yours) {
                Ok(yours) => {
                    self.yours = self.checked(yours, texts.yours);
                    self.source = Source::Yours;
                }
                Err(m) => self.keep(m, texts),
            }
        }
        self.data = merged(&self.defaults, &self.yours);
    }

    /// Handles a user's file that can't be read. The config that was read before is kept. When the bar
    /// starts, the last one that worked is used instead.
    fn keep(&mut self, mistake: Mistake, texts: Texts) {
        let why = if mistake.comma { "a_comma_missing_at_the_end" } else { "line" };
        let why = Say::Key(why.into(), vec![("line", mistake.line.into())]);
        self.problem("problem.config_unreadable", vec![("why", why)], Some(mistake.line));
        self.stale = self.source == Source::Yours;
        if self.source == Source::Defaults
            && !texts.last_good.trim().is_empty()
            && let Ok(last) = object(texts.last_good)
        {
            let said = std::mem::take(&mut self.problems);
            self.yours = self.checked(last, texts.last_good);
            self.problems = said;
            self.source = Source::LastGood;
        }
    }

    /// Checks the user's settings. A setting that the bar doesn't know is reported but kept. A setting with
    /// the wrong kind of value is reported and left out.
    fn checked(&mut self, yours: Object, src: &str) -> Object {
        let mut out = Object::new();
        for (key, value) in yours {
            let want = self
                .defaults
                .get(&key)
                .map(kind)
                .or_else(|| ALSO.iter().find(|(name, _)| *name == key).map(|(_, kind)| *kind));
            let line = text::line_of(src, &key);
            match want {
                // Instead of a place, "location" and "home" may say where the place is saved.
                Some(want) if kind(&value) != want && !is_kept_elsewhere(&key, &value) => {
                    let word = |kind| Say::key(&format!("kind.{kind}"));
                    let values = vec![
                        ("setting", key.as_str().into()),
                        ("want", word(want)),
                        ("got", word(kind(&value))),
                    ];
                    self.problem("problem.wrong_kind", values, line);
                    continue;
                }
                Some(_) => {}
                None => self.problem("problem.unknown_setting", vec![("setting", key.as_str().into())], line),
            }
            if key == "bar" {
                for row in ["left", "center", "right"] {
                    if value.get(row).is_some_and(|r| !r.is_array()) {
                        let line = text::line_within(src, &["bar", row]);
                        self.problem("problem.row_not_a_list", vec![("row", row.into())], line);
                    }
                }
            }
            out.insert(key, value);
        }
        out
    }

    fn problem(&mut self, key: &'static str, values: Vec<(&'static str, Say)>, line: Option<usize>) {
        self.problems.push(Problem { key, values, file: self.path.clone(), line, fixes: Vec::new() });
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn source(&self) -> Source {
        self.source
    }

    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// The path of the user's file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The whole config, with the user's settings over the defaults.
    pub fn data(&self) -> &Object {
        &self.data
    }

    /// Returns a text setting. It is empty if the setting doesn't exist.
    pub fn text(&self, key: &str) -> &str {
        self.data.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.data.get(key).and_then(Json::as_bool).unwrap_or_default()
    }

    /// Returns one value inside an object setting, such as `get("fonts", "bar")`.
    pub fn get(&self, object: &str, key: &str) -> Option<&Json> {
        self.data.get(object)?.get(key)
    }

    /// The user's own settings that are in use, without the defaults.
    pub fn own(&self) -> &Object {
        &self.yours
    }

    /// Returns the default value of a setting.
    pub fn default_of(&self, key: &str) -> Option<&Json> {
        self.defaults.get(key)
    }

    /// Returns the kind of value that a setting takes, or `None` if the bar doesn't have the setting.
    pub fn kind_of(&self, key: &str) -> Option<&'static str> {
        let also = || ALSO.iter().find(|(name, _)| *name == key).map(|(_, kind)| *kind);
        self.defaults.get(key).map(kind).or_else(also)
    }

    /// Returns the default value of a text setting, whatever the user has set. It is empty if there is none.
    pub fn default_text(&self, key: &str) -> &str {
        self.defaults.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    /// Returns the bars of a screen. `screen` is the screen's name, such as "DP-1".
    pub fn bars(&self, screen: &str) -> Vec<Bar> {
        layout::bars(&self.data, screen, None)
    }

    /// Returns the bars of a screen while a mode is on. `over` is the mode's own `"bar"`, if it has one.
    pub fn bars_over(&self, screen: &str, over: Option<&Json>) -> Vec<Bar> {
        layout::bars(&self.data, screen, over)
    }

    /// Returns the pills that run without being on the bar.
    pub fn services(&self) -> Vec<Pill> {
        layout::services(&self.data)
    }
}

/// Whether the value says where a place is saved, instead of being one. "keyring" means that it is in the
/// keyring. "home" means that the bar is at the user's home, and is only for "location".
fn is_kept_elsewhere(key: &str, value: &Json) -> bool {
    match value.as_str() {
        Some("keyring") => key == "location" || key == "home",
        Some("home") => key == "location",
        _ => false,
    }
}

/// Reads a text as a JSON object. An empty text is a mistake.
pub fn object(src: &str) -> Result<Object, Mistake> {
    match text::read(src)? {
        Json::Object(o) => Ok(o),
        _ => Err(Mistake { line: 1, comma: false }),
    }
}

/// Returns the kind of a value. The language files have a name for each, such as "kind.list".
pub(crate) fn kind(v: &Json) -> &'static str {
    match v {
        Json::Array(_) => "list",
        Json::Null => "null",
        Json::Object(_) => "object",
        Json::Bool(_) => "boolean",
        Json::Number(_) => "number",
        Json::String(_) => "text",
    }
}

fn merged(defaults: &Object, yours: &Object) -> Object {
    let mut out = defaults.clone();
    for (key, value) in yours {
        match (out.get_mut(key), value) {
            (Some(Json::Object(base)), Json::Object(over)) if key != "bar" && key != "monitors" => {
                base.extend(over.clone());
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    out
}
