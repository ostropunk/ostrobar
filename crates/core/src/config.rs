//! The config. It is the bar's defaults, from `config.default.json`, with the user's `config.json` over them.
//!
//! A value in the user's file replaces the default. An object, such as "look" or "units", is merged key by
//! key, but the rows in "bar" and "monitors" are always replaced as a whole. If the user's file is broken by
//! an edit, the bar keeps what it read before.

use crate::{
    Object,
    json_text::{self, JsonError},
    layout::{self, Bar, Pill},
    problem::{Problem, TextValue},
};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};

/// Where the config that the bar uses comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// Only the defaults, because the user has no config.
    #[default]
    Defaults,
    User,
    /// The user's config as it was when it last worked, because the file was broken when the bar started.
    LastGood,
}

/// The text of each file. It is empty if the file doesn't exist.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConfigTexts<'a> {
    pub defaults: &'a str,
    pub user: &'a str,
    pub last_good: &'a str,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    defaults: Object,
    user_settings: Object,
    all_settings: Object,
    source: Source,
    /// Whether the user's file is broken now, so that what was read before is still used.
    is_stale: bool,
    problems: Vec<Problem>,
    default_path: PathBuf,
    user_path: PathBuf,
}

/// Settings that the default config only has in a comment, with the kind of value each one takes.
const COMMENTED_SETTINGS: [(&str, &str); 4] =
    [("automations", "list"), ("automationsOn", "boolean"), ("monitors", "object"), ("home", "object")];

impl Config {
    pub fn new(default_path: &Path, user_path: &Path) -> Self {
        Self { default_path: default_path.into(), user_path: user_path.into(), ..Self::default() }
    }

    /// Reads the config again, when the bar starts and when a file has changed.
    pub fn read(&mut self, texts: ConfigTexts) {
        self.problems.clear();
        match read_object(texts.defaults) {
            Ok(defaults) => self.defaults = defaults,
            Err(mistake) => self.problems.push(Problem {
                fixes: Vec::new(),
                key: "problem.defaults_damaged",
                values: vec![("line", mistake.line.into())],
                file: self.default_path.clone(),
                line: Some(mistake.line),
            }),
        }
        self.is_stale = false;
        if texts.user.trim().is_empty() {
            self.user_settings = Object::new();
            self.source = Source::Defaults;
        } else {
            match read_object(texts.user) {
                Ok(user_settings) => {
                    self.user_settings = self.take_valid_settings(user_settings, texts.user);
                    self.source = Source::User;
                }
                Err(mistake) => self.handle_broken_file(mistake, texts),
            }
        }
        self.all_settings = merge(&self.defaults, &self.user_settings);
    }

    /// Handles a user's file that can't be read. The config that was read before is kept. When the bar
    /// starts, the last one that worked is used instead.
    fn handle_broken_file(&mut self, mistake: JsonError, texts: ConfigTexts) {
        let reason_key = if mistake.is_comma_missing { "a_comma_missing_at_the_end" } else { "line" };
        let reason = TextValue::Key(reason_key.into(), vec![("line", mistake.line.into())]);
        self.add_problem("problem.config_unreadable", vec![("why", reason)], Some(mistake.line));
        self.is_stale = self.source == Source::User;
        if self.source == Source::Defaults
            && !texts.last_good.trim().is_empty()
            && let Ok(last_good) = read_object(texts.last_good)
        {
            let problems_before = std::mem::take(&mut self.problems);
            self.user_settings = self.take_valid_settings(last_good, texts.last_good);
            self.problems = problems_before;
            self.source = Source::LastGood;
        }
    }

    /// Checks the user's settings. A setting that the bar doesn't know is reported but kept. A setting with
    /// the wrong kind of value is reported and left out.
    fn take_valid_settings(&mut self, user_settings: Object, src: &str) -> Object {
        let mut valid_settings = Object::new();
        for (key, value) in user_settings {
            let expected_kind =
                self.defaults.get(&key).map(value_kind).or_else(|| {
                    COMMENTED_SETTINGS.iter().find(|(name, _)| *name == key).map(|(_, kind)| *kind)
                });
            let line = json_text::line_of_key(src, &key);
            match expected_kind {
                // Instead of a place, "location" and "home" may say where the place is saved.
                Some(expected_kind)
                    if value_kind(&value) != expected_kind
                        && !is_location_saved_elsewhere(&key, &value)
                        // The default would show everything, but the user has tried to hide something. `captures` hides the bar
                        // and tells about the mistake.
                        && key != "captures" =>
                {
                    let kind_name = |kind| TextValue::from_key(&format!("kind.{kind}"));
                    let values = vec![
                        ("setting", key.as_str().into()),
                        ("want", kind_name(expected_kind)),
                        ("got", kind_name(value_kind(&value))),
                    ];
                    self.add_problem("problem.wrong_kind", values, line);
                    continue;
                }
                Some(_) => {}
                None => {
                    self.add_problem("problem.unknown_setting", vec![("setting", key.as_str().into())], line)
                }
            }
            if key == "bar" {
                for row in ["left", "center", "right"] {
                    if value.get(row).is_some_and(|r| !r.is_array()) {
                        let line = json_text::line_of_path(src, &["bar", row]);
                        self.add_problem("problem.row_not_a_list", vec![("row", row.into())], line);
                    }
                }
            }
            valid_settings.insert(key, value);
        }
        valid_settings
    }

    fn add_problem(
        &mut self,
        key: &'static str,
        values: Vec<(&'static str, TextValue)>,
        line: Option<usize>,
    ) {
        self.problems.push(Problem { key, values, file: self.user_path.clone(), line, fixes: Vec::new() });
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn source(&self) -> Source {
        self.source
    }

    pub fn is_stale(&self) -> bool {
        self.is_stale
    }

    /// The path of the user's file.
    pub fn user_path(&self) -> &Path {
        &self.user_path
    }

    /// The whole config, with the user's settings over the defaults.
    pub fn all_settings(&self) -> &Object {
        &self.all_settings
    }

    /// Returns a text setting. It is empty if the setting doesn't exist.
    pub fn text_setting(&self, key: &str) -> &str {
        self.all_settings.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.all_settings.get(key).and_then(Json::as_bool).unwrap_or_default()
    }

    /// Returns one value inside an object setting, such as `get("fonts", "bar")`.
    pub fn get(&self, object: &str, key: &str) -> Option<&Json> {
        self.all_settings.get(object)?.get(key)
    }

    /// The user's own settings that are in use, without the defaults.
    pub fn user_settings(&self) -> &Object {
        &self.user_settings
    }

    /// Returns the default value of a setting.
    pub fn default_value(&self, key: &str) -> Option<&Json> {
        self.defaults.get(key)
    }

    /// Returns the kind of value that a setting takes, or `None` if the bar doesn't have the setting.
    pub fn setting_kind(&self, key: &str) -> Option<&'static str> {
        let commented_kind =
            || COMMENTED_SETTINGS.iter().find(|(name, _)| *name == key).map(|(_, kind)| *kind);
        self.defaults.get(key).map(value_kind).or_else(commented_kind)
    }

    /// Returns the default value of a text setting, whatever the user has set. It is empty if there is none.
    pub fn default_text(&self, key: &str) -> &str {
        self.defaults.get(key).and_then(Json::as_str).unwrap_or_default()
    }

    /// Returns the bars of a screen. `screen` is the screen's name, such as "DP-1".
    pub fn bars(&self, screen: &str) -> Vec<Bar> {
        layout::bars_on_screen(&self.all_settings, screen, None)
    }

    /// Returns the bars of a screen while a mode is on. `mode_bar` is the mode's own `"bar"`, if it has one.
    pub fn mode_bars(&self, screen: &str, mode_bar: Option<&Json>) -> Vec<Bar> {
        layout::bars_on_screen(&self.all_settings, screen, mode_bar)
    }

    /// Returns the pills that run without being on the bar.
    pub fn services(&self) -> Vec<Pill> {
        layout::service_pills(&self.all_settings)
    }
}

/// Whether the value says where a place is saved, instead of being one. "keyring" means that it is in the
/// keyring. "home" means that the bar is at the user's home, and is only for "location".
fn is_location_saved_elsewhere(key: &str, value: &Json) -> bool {
    match value.as_str() {
        Some("keyring") => key == "location" || key == "home",
        Some("home") => key == "location",
        _ => false,
    }
}

/// Reads a text as a JSON object. An empty text is a mistake.
pub fn read_object(src: &str) -> Result<Object, JsonError> {
    match json_text::read_json(src)? {
        Json::Object(o) => Ok(o),
        _ => Err(JsonError { line: 1, is_comma_missing: false }),
    }
}

/// Returns the kind of a value. The language files have a name for each, such as "kind.list".
pub(crate) fn value_kind(value: &Json) -> &'static str {
    match value {
        Json::Array(_) => "list",
        Json::Null => "null",
        Json::Object(_) => "object",
        Json::Bool(_) => "boolean",
        Json::Number(_) => "number",
        Json::String(_) => "text",
    }
}

fn merge(defaults: &Object, user_settings: &Object) -> Object {
    let mut merged = defaults.clone();
    for (key, value) in user_settings {
        match (merged.get_mut(key), value) {
            (Some(Json::Object(default_object)), Json::Object(user_object))
                if key != "bar" && key != "monitors" =>
            {
                default_object.extend(user_object.clone());
            }
            _ => {
                merged.insert(key.clone(), value.clone());
            }
        }
    }
    merged
}
