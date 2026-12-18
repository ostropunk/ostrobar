//! Which key does what: the user's `keys.json`, the same file as the QML bar's, over a preset (`keys/`). It's
//! only read: the QML bar's `ostrobar keys` makes and changes it.

use crate::{
    Object, config,
    problem::{Problem, Say},
    text,
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::Path};

/// What the bar itself does on a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Left,
    Right,
    Up,
    Down,
    Next,
    Previous,
    Use,
    Back,
    NextBar,
    PreviousBar,
}

impl Act {
    const ALL: [(&'static str, Self); 10] = [
        ("bar.left", Self::Left),
        ("bar.right", Self::Right),
        ("bar.up", Self::Up),
        ("bar.down", Self::Down),
        ("bar.next", Self::Next),
        ("bar.previous", Self::Previous),
        ("bar.use", Self::Use),
        ("bar.back", Self::Back),
        ("bar.nextBar", Self::NextBar),
        ("bar.previousBar", Self::PreviousBar),
    ];

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|(n, _)| *n == name).map(|(_, act)| act)
    }
}

/// A key as it's pressed, or written in the file: in one spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub logo: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

const MODIFIERS: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];

/// The names `keys.json` has (in lower case), and what GTK calls them where that's another.
const NAMES: [(&str, &str); 15] = [
    ("left", "left"),
    ("right", "right"),
    ("up", "up"),
    ("down", "down"),
    ("tab", "iso_left_tab"),
    ("return", "return"),
    ("enter", "kp_enter"),
    ("space", "space"),
    ("escape", "escape"),
    ("backspace", "backspace"),
    ("delete", "delete"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "page_up"),
    ("pagedown", "page_down"),
];

impl Key {
    /// "Shift+Tab", "h", "?"; none for one the bar can't know.
    pub fn written(text: &str) -> Option<Self> {
        let (before, key) = match text.strip_suffix('+') {
            // (the key "+" itself)
            Some(before) => (before.strip_suffix('+').unwrap_or(before), "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let held: Vec<_> = before.split('+').filter(|m| !m.is_empty()).collect();
        if held.iter().any(|m| !MODIFIERS.contains(m)) {
            return None;
        }
        let key = key.to_lowercase();
        let number = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
        let known = key.chars().count() == 1
            || key == "insert"
            || key.starts_with("xf86")
            || key == "print"
            || number.is_some_and(|n| (1..=24).contains(&n))
            || NAMES.iter().any(|(name, _)| *name == key);
        known.then(|| Self::spelt(MODIFIERS.map(|m| held.contains(&m)), &key))
    }

    /// As GTK has it: the key's name ("Left", "ISO_Left_Tab", "a"), and the character it types, if any.
    pub fn pressed(name: &str, typed: Option<char>, held: Held) -> Self {
        let name = name.to_lowercase();
        let Held { logo, control, alt, mut shift } = held;
        let named =
            NAMES.iter().find(|(own, gtk)| *gtk == name || *own == name).map(|(own, _)| (*own).to_owned());
        let key = match (named, typed) {
            (Some(key), _) => key,
            (None, Some(c)) if !c.is_control() && !c.is_whitespace() => {
                // (a character as it's typed: Shift is in it already; a letter or a digit has it beside it)
                shift &= c.is_alphanumeric();
                c.to_lowercase().collect()
            }
            _ => name,
        };
        Self::spelt([logo, control, alt, shift], &key)
    }

    /// A character: in a text field it's typed.
    pub fn types(&self) -> bool {
        self.typed().is_some()
    }

    /// What it types, if it's a character.
    pub fn typed(&self) -> Option<String> {
        let (key, shift) = self.0.strip_prefix("Shift+").map_or((self.0.as_str(), false), |key| (key, true));
        match key {
            "space" => Some(" ".into()),
            _ if key.chars().count() != 1 => None,
            _ if shift => Some(key.to_uppercase()),
            _ => Some(key.into()),
        }
    }

    /// Its name, held with nothing ("pageup").
    pub fn name(&self) -> &str {
        &self.0
    }

    fn spelt(held: [bool; 4], key: &str) -> Self {
        let held = MODIFIERS.iter().zip(held).filter(|(_, h)| *h).map(|(m, _)| *m);
        Self(held.chain([key]).collect::<Vec<_>>().join("+"))
    }
}

/// The keys as they are now.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    yours: Object,
    bar: Vec<(Key, Act)>,
    pub problems: Vec<Problem>,
}

impl Keys {
    /// `yours` as text (nothing: no file), and the preset that holds until there is one. A file that can't be
    /// read leaves the keys as they were.
    pub fn read(&mut self, yours: &str, preset: &Object, path: &Path) {
        self.problems.clear();
        let mut wrong = |key, values: &[(&'static str, &str)], line| {
            let values = values.iter().map(|(name, v)| (*name, Say::from(*v))).collect();
            self.problems.push(Problem { key, values, file: path.into(), line });
        };
        if yours.trim().is_empty() {
            self.yours = Object::new();
        } else {
            match config::object(yours) {
                Ok(object) => self.yours = object,
                Err(mistake) => wrong("problem.keys_unreadable", &[], Some(mistake.line)),
            }
        }
        let part = |of: &Object| of.get("bar").and_then(Json::as_object).cloned();
        let Some(bar) = part(&self.yours).or_else(|| part(preset)) else { return };
        self.bar.clear();
        // (in the file's order: of two with the same key, the first gets it)
        let mut bar: Vec<_> =
            bar.iter().map(|(name, keys)| (text::line_within(yours, &["bar", name]), name, keys)).collect();
        bar.sort_by_key(|(line, ..)| *line);
        for (line, name, keys) in bar {
            let Some(act) = Act::named(name) else {
                wrong("problem.keys_unknown_action", &[("action", name)], line);
                continue;
            };
            for written in texts(keys) {
                let Some(key) = Key::written(written) else {
                    wrong("problem.keys_bad_key", &[("key", written), ("action", name)], line);
                    continue;
                };
                match self.bar.iter().find(|(k, _)| *k == key) {
                    Some((_, other)) if *other != act => {
                        let other = Act::ALL.iter().find(|(_, a)| a == other).map_or("", |(n, _)| n);
                        let values = [("key", written), ("other", other), ("action", name)];
                        wrong("problem.keys_twice", &values, line);
                    }
                    Some(_) => {}
                    None => self.bar.push((key, act)),
                }
            }
        }
    }

    pub fn act(&self, key: &Key) -> Option<Act> {
        self.bar.iter().find(|(k, _)| k == key).map(|(_, act)| *act)
    }

    /// One of a pill's own ("mail.reply"): by the user's file, else as the pill has them (its "keys").
    pub fn of_pill(&self, pill: &str, own: Option<&Json>, key: &Key) -> Option<String> {
        let keys = self.pills(pill, own)?;
        let is = |keys: &Json| texts(keys).any(|k| Key::written(k).as_ref() == Some(key));
        keys.iter().find(|(_, keys)| is(keys)).map(|(action, _)| action.clone())
    }

    /// All of a pill's own, for it to show.
    pub fn all_of_pill(&self, pill: &str, own: Option<&Json>) -> BTreeMap<String, Vec<String>> {
        let keys = self.pills(pill, own).into_iter().flatten();
        keys.map(|(action, keys)| (action.clone(), texts(keys).map(Into::into).collect())).collect()
    }

    fn pills<'a>(&'a self, pill: &str, own: Option<&'a Json>) -> Option<&'a Object> {
        self.yours.get(pill).filter(|k| k.is_object()).or(own)?.as_object()
    }
}

/// A key, or a list of them.
fn texts(keys: &Json) -> impl Iterator<Item = &str> {
    let list = keys.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(keys));
    list.iter().filter_map(Json::as_str)
}
