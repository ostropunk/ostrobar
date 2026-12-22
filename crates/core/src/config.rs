//! The config: the bar's defaults (`config.default.json`) with the user's `config.json` over them.
//!
//! A value of the user's replaces the default's; an object ("look", "units" …) is merged key by key,
//! but the rows ("bar", "monitors") are always taken whole. A broken edit keeps what was read before.

use crate::{
    Object,
    layout::{self, Bar, Pill},
    problem::{Problem, Say},
    text::{self, Mistake},
};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};

/// What the bar runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// The defaults alone: the user has no config.
    #[default]
    Defaults,
    Yours,
    /// The user's was broken at start: as it was when it last worked.
    LastGood,
}

/// The files' text, "" for one that isn't there.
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
    /// The user's file is broken now: what was read before it still holds.
    stale: bool,
    problems: Vec<Problem>,
    default_path: PathBuf,
    path: PathBuf,
}

/// Settings the defaults only have as a comment: what kind they are.
const ALSO: [(&str, &str); 4] =
    [("automations", "list"), ("automationsOn", "boolean"), ("monitors", "object"), ("home", "object")];

impl Config {
    pub fn new(default_path: &Path, path: &Path) -> Self {
        Self { default_path: default_path.into(), path: path.into(), ..Self::default() }
    }

    /// Read again: at start and when a file changed.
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

    /// The user's file can't be read: what was read before it stays, or at start the last that worked.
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

    /// A setting the bar doesn't know is pointed out; one of the wrong kind is, and left out.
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
                // (the places may say where they're kept instead)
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

    /// Where the user's file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Everything, merged.
    pub fn data(&self) -> &Object {
        &self.data
    }

    /// A setting that's text, "" when it isn't there.
    pub fn text(&self, key: &str) -> &str {
        self.data.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.data.get(key).and_then(Json::as_bool).unwrap_or_default()
    }

    /// An object's entry: `get("fonts", "bar")`.
    pub fn get(&self, object: &str, key: &str) -> Option<&Json> {
        self.data.get(object)?.get(key)
    }

    /// The user's own settings, as they hold.
    pub fn own(&self) -> &Object {
        &self.yours
    }

    /// The default for a setting.
    pub fn default_of(&self, key: &str) -> Option<&Json> {
        self.defaults.get(key)
    }

    /// What kind a setting is, if the bar has it.
    pub fn kind_of(&self, key: &str) -> Option<&'static str> {
        let also = || ALSO.iter().find(|(name, _)| *name == key).map(|(_, kind)| *kind);
        self.defaults.get(key).map(kind).or_else(also)
    }

    /// The default for a setting, whatever the user's says.
    pub fn default_text(&self, key: &str) -> &str {
        self.defaults.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    /// The bars of a screen, by its name ("DP-1").
    pub fn bars(&self, screen: &str) -> Vec<Bar> {
        layout::bars(&self.data, screen, None)
    }

    /// Those while a mode is on that has a `"bar"` of its own.
    pub fn bars_over(&self, screen: &str, over: Option<&Json>) -> Vec<Bar> {
        layout::bars(&self.data, screen, over)
    }

    /// The pills that are to run without being on the bar.
    pub fn services(&self) -> Vec<Pill> {
        layout::services(&self.data)
    }
}

/// "keyring": the place is kept there; "home": the bar's place is the user's home.
fn is_kept_elsewhere(key: &str, value: &Json) -> bool {
    match value.as_str() {
        Some("keyring") => key == "location" || key == "home",
        Some("home") => key == "location",
        _ => false,
    }
}

/// The text as an object; empty text isn't one.
pub fn object(src: &str) -> Result<Object, Mistake> {
    match text::read(src)? {
        Json::Object(o) => Ok(o),
        _ => Err(Mistake { line: 1, comma: false }),
    }
}

/// A value's kind, as the languages name it ("kind.list").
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
