//! Decides which key does what. The user's `keys.json` goes over a preset from `keys/` and over the keys that
//! each pill comes with. An action that isn't in the user's file keeps the keys it comes with, and `[]` means
//! that it has none.

use crate::programs::quote_for_shell;
use crate::{
    Object, config, edit,
    folders::{self, Folders},
    json_text, pills,
    problem::{Problem, TextValue},
};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// What a key can make the bar itself do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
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

impl BarAction {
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

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, action)| *action == self).map_or("", |(name, _)| name)
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|(n, _)| *n == name).map(|(_, action)| action)
    }
}

/// A key with its modifiers. It is spelled in one way only, whether it was pressed or read from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub logo: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

/// The part of the file with the bar's own keys. The other parts are `DESKTOP_PART` and one for each pill.
pub const BAR_PART: &str = "bar";
/// The part with the shortcuts that work anywhere on the desktop, which the compositor handles. The name
/// can't change: users have it in their files.
pub const DESKTOP_PART: &str = "hyprland";
/// The text that a new file starts with.
pub const NEW_KEYS_TEXT: &str =
    "// Your own keys for the bar, over those it comes with: docs/reference/keys.md.\n{\n}\n";

const MODIFIER_NAMES: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];

/// The names of keys in `keys.json`, in lower case, and what GTK calls each of them.
const KEY_NAMES: [(&str, &str); 15] = [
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
    /// Reads a key as it is written in the file, such as "Shift+Tab", "h" or "?". Returns `None` if the bar
    /// doesn't know the key.
    pub fn from_text(text: &str) -> Option<Self> {
        let (modifiers_text, key) = match text.strip_suffix('+') {
            // The key is "+" itself.
            Some(modifiers_text) => (modifiers_text.strip_suffix('+').unwrap_or(modifiers_text), "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let modifiers: Vec<_> = modifiers_text.split('+').filter(|m| !m.is_empty()).collect();
        if modifiers.iter().any(|m| !MODIFIER_NAMES.contains(m)) {
            return None;
        }
        let key = key.to_lowercase();
        let function_number = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
        let is_known = key.chars().count() == 1
            || key == "insert"
            || key.starts_with("xf86")
            || key == "print"
            || function_number.is_some_and(|n| (1..=24).contains(&n))
            || KEY_NAMES.iter().any(|(name, _)| *name == key);
        is_known.then(|| Self::with_modifiers(MODIFIER_NAMES.map(|m| modifiers.contains(&m)), &key))
    }

    /// Reads a key that was pressed. `name` is GTK's name for it, such as "Left", "ISO_Left_Tab" or "a".
    /// `typed_character` is the character that it types, if any.
    pub fn from_press(name: &str, typed_character: Option<char>, modifiers: Modifiers) -> Self {
        let name = name.to_lowercase();
        let Modifiers { logo, control, alt, mut shift } = modifiers;
        let known_name = KEY_NAMES
            .iter()
            .find(|(file_name, gtk_name)| *gtk_name == name || *file_name == name)
            .map(|(file_name, _)| (*file_name).to_owned());
        let key = match (known_name, typed_character) {
            (Some(key), _) => key,
            (None, Some(character)) if !character.is_control() && !character.is_whitespace() => {
                // A sign such as "?" already depends on Shift, so Shift isn't counted. With a letter or a
                // digit, Shift is kept as a modifier.
                shift &= character.is_alphanumeric();
                character.to_lowercase().collect()
            }
            _ => name,
        };
        Self::with_modifiers([logo, control, alt, shift], &key)
    }

    /// Returns a pressed key as it is written in the file, such as "Super+Shift+r" or "PageUp". Returns
    /// `None` if the bar can't recognize the key. The arguments are the same as for [`Self::from_press`].
    pub fn text_of_press(name: &str, typed_character: Option<char>, modifiers: Modifiers) -> Option<String> {
        let key = Self::from_press(name, typed_character, modifiers);
        let mut key_name = key.0.as_str();
        for modifier in MODIFIER_NAMES {
            key_name =
                key_name.strip_prefix(modifier).and_then(|rest| rest.strip_prefix('+')).unwrap_or(key_name);
        }
        let modifiers_text = &key.0[..key.0.len() - key_name.len()];
        let file_name = match key_name {
            "pageup" => "PageUp".into(),
            "pagedown" => "PageDown".into(),
            _ if key_name.starts_with("xf86") => name.to_owned(),
            _ if key_name.chars().count() == 1 => key_name.to_owned(),
            _ => key_name[..1].to_uppercase() + &key_name[1..],
        };
        let key_text = format!("{modifiers_text}{file_name}");
        (Self::from_text(&key_text)? == key).then_some(key_text)
    }

    /// Whether the key types a character, so that it belongs to a text field that has the keyboard focus.
    pub fn types_character(&self) -> bool {
        self.typed_text().is_some()
    }

    /// Returns the character that the key types, if it types one.
    pub fn typed_text(&self) -> Option<String> {
        let (key, has_shift) =
            self.0.strip_prefix("Shift+").map_or((self.0.as_str(), false), |key| (key, true));
        match key {
            "space" => Some(" ".into()),
            _ if key.chars().count() != 1 => None,
            _ if has_shift => Some(key.to_uppercase()),
            _ => Some(key.into()),
        }
    }

    /// Returns the key's name in lower case, such as "pageup". If modifiers are held, they come before it, as
    /// in "Ctrl+pageup".
    pub fn name(&self) -> &str {
        &self.0
    }

    fn with_modifiers(is_held: [bool; 4], key: &str) -> Self {
        let held_names = MODIFIER_NAMES.iter().zip(is_held).filter(|(_, h)| *h).map(|(m, _)| *m);
        Self(held_names.chain([key]).collect::<Vec<_>>().join("+"))
    }
}

/// A shortcut that works anywhere on the desktop. The compositor handles the key, and runs one of the bar's
/// commands.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Shortcut {
    #[serde(skip)]
    pub action: String,
    /// The pill that the shortcut belongs to. It is empty for the bar's own.
    #[serde(skip)]
    pub pill: String,
    pub keys: Vec<String>,
    /// The arguments to `ostrobar`, such as "launcher toggle".
    #[serde(rename = "call")]
    pub command: String,
    /// Whether the shortcut also works on the lock screen.
    #[serde(default)]
    pub locked: bool,
    /// Whether the command is repeated while the key is held.
    #[serde(default)]
    pub repeating: bool,
    /// Whether the command opens a menu of the apps. The setup then uses it for the menu in Hyprland's
    /// example config.
    #[serde(rename = "opensAppMenu", default)]
    pub opens_app_menu: bool,
}

/// Every action that can have a key, with the keys it comes with.
#[derive(Debug, Clone, Default)]
pub struct DefaultKeys {
    pub bar: Object,
    /// The actions in each pill's card, by the pill's name.
    pub cards: BTreeMap<String, Object>,
    pub desktop: Vec<Shortcut>,
}

impl DefaultKeys {
    /// Reads the actions from the files of the bar and the pills. `modes` are the names of the user's modes,
    /// and each one gets a shortcut without a key.
    pub fn read<'a>(folders: &Folders, vim: bool, modes: impl Iterator<Item = &'a String>) -> Self {
        let read_object = |path: &Path| {
            let text = folders::read_file(path).ok().flatten()?;
            config::read_object(&text).map_err(|e| log::warn!("{}: line {}", path.display(), e.line)).ok()
        };
        let preset = read_object(&folders.preset_keys(vim)).unwrap_or_default();
        let bar = preset.get(BAR_PART).and_then(Json::as_object).cloned().unwrap_or_default();
        let mut desktop = read_shortcuts("", read_object(&folders.desktop_keys()).unwrap_or_default());
        desktop.extend(modes.map(|mode| Shortcut {
            action: format!("mode.{mode}"),
            pill: String::new(),
            keys: Vec::new(),
            command: format!("mode toggle {}", quote_for_shell(mode)),
            locked: false,
            repeating: false,
            opens_app_menu: false,
        }));
        let mut cards = BTreeMap::new();
        for pill in folders.pill_names() {
            let pill_config = pills::read_pill_config(folders, &pill);
            if let Some(keys) =
                pill_config.get("keys").and_then(Json::as_object).filter(|keys| !keys.is_empty())
            {
                cards.insert(pill.clone(), keys.clone());
            }
            desktop.extend(read_shortcuts(
                &pill,
                pill_config.get(DESKTOP_PART).and_then(Json::as_object).cloned().unwrap_or_default(),
            ));
        }
        Self { bar, cards, desktop }
    }

    /// Returns the actions in one part of the file, each with the keys it comes with.
    fn part_keys(&self, part: &str) -> Option<Object> {
        match part {
            BAR_PART => Some(self.bar.clone()),
            DESKTOP_PART => Some(self.desktop.iter().map(|s| (s.action.clone(), json!(s.keys))).collect()),
            pill => self.cards.get(pill).cloned(),
        }
    }
}

fn read_shortcuts(pill: &str, shortcuts: Object) -> Vec<Shortcut> {
    let read_shortcut = |(action, settings)| {
        let shortcut: Result<Shortcut, _> = serde_json::from_value(settings);
        let shortcut = shortcut.map_err(|e| log::warn!("the shortcut \"{action}\": {e}")).ok()?;
        Some(Shortcut { action, pill: pill.into(), ..shortcut })
    };
    shortcuts.into_iter().filter_map(read_shortcut).collect()
}

/// A key that the compositor already uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositorKey {
    pub key: Key,
    /// The key as it is shown to the user, such as "Super+Q".
    pub shown_key: String,
    pub description: String,
    /// The bar's command that the key runs, if it runs one.
    pub command: Option<String>,
    /// Whether the bar itself added it, from a [`Shortcut`].
    pub is_from_bar: bool,
}

/// The keys that are in use now.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    user_keys: Object,
    default_keys: DefaultKeys,
    bar_keys: Vec<(Key, BarAction)>,
    path: PathBuf,
    pub problems: Vec<Problem>,
}

/// The name of an action, and its keys as they are written.
type ActionWithKeys = (String, Vec<String>);

impl Keys {
    /// Reads the user's file, whose text is `user_text`. It is empty if there is no file. If the file can't be
    /// read, the user's keys stay as they were.
    pub fn read(&mut self, user_text: &str, default_keys: DefaultKeys, path: &Path) {
        (self.default_keys, self.path, self.problems) = (default_keys, path.into(), Vec::new());
        let mut broken_line = None;
        if user_text.trim().is_empty() {
            self.user_keys = Object::new();
        } else {
            match config::read_object(user_text) {
                Ok(object) => self.user_keys = object,
                Err(mistake) => broken_line = Some(mistake.line),
            }
        }
        let parts: Vec<_> = self.user_keys.keys().cloned().collect();
        for part in &parts {
            if self.default_keys.part_keys(part).is_none() || !self.user_keys[part].is_object() {
                self.add_problem(
                    "problem.keys_unknown_part",
                    vec![("part", part.as_str().into())],
                    json_text::line_of_path(user_text, &[part]),
                );
            }
        }
        let bar_part = self.read_part(BAR_PART, user_text);
        self.bar_keys = bar_part
            .into_iter()
            .filter_map(|(key, action)| Some((key, BarAction::from_name(&action)?)))
            .collect();
        let other_parts: Vec<_> =
            parts.iter().filter(|part| *part != BAR_PART && self.user_keys[*part].is_object()).collect();
        for part in other_parts {
            for (key, action) in self.read_part(part, user_text) {
                // A key that the pill comes with may be the same as one of the bar's on purpose. In a card
                // that was opened with the mouse, the pill's key goes first.
                let pill_keys = self
                    .default_keys
                    .part_keys(part)
                    .and_then(|actions| actions.get(&action).cloned())
                    .unwrap_or_default();
                let bar_action = self
                    .bar_keys
                    .iter()
                    .find(|(k, _)| *k == key && part != DESKTOP_PART)
                    .map(|(_, action)| action.name());
                if let Some(bar_action) = bar_action
                    .filter(|_| !key_texts(&pill_keys).any(|k| Key::from_text(k).as_ref() == Some(&key)))
                {
                    let values = vec![
                        ("part", part.as_str().into()),
                        ("key", key.0.as_str().into()),
                        ("action", action.as_str().into()),
                        ("other", bar_action.into()),
                    ];
                    self.add_problem(
                        "problem.keys_hidden",
                        values,
                        json_text::line_of_path(user_text, &[part, &action]),
                    );
                }
            }
        }
        if let Some(broken_line) = broken_line {
            // The checks above were made on the keys from before, so their problems don't belong to this
            // file.
            self.problems.clear();
            self.add_problem("problem.keys_unreadable", Vec::new(), Some(broken_line));
        }
    }

    fn add_problem(
        &mut self,
        key: &'static str,
        values: Vec<(&'static str, TextValue)>,
        line: Option<usize>,
    ) {
        self.problems.push(Problem { key, values, file: self.path.clone(), line, fixes: Vec::new() });
    }

    /// Returns the keys in one part, each with its action. If two actions have the same key, the first one in
    /// the file gets it. Everything that is wrong is added to the problems.
    fn read_part(&mut self, part: &str, src: &str) -> Vec<(Key, String)> {
        let default_keys = self.default_keys.part_keys(part).unwrap_or_default();
        let user_keys = self.user_keys.get(part).and_then(Json::as_object).cloned().unwrap_or_default();
        let mut actions: Vec<_> = user_keys
            .iter()
            .map(|(name, keys)| (json_text::line_of_path(src, &[part, name]), name, keys))
            .collect();
        actions.sort_by_key(|(line, ..)| *line);
        // Shortcuts that aren't in the user's file are left out. They only count if their pill is there, and
        // that isn't known here.
        actions.extend(
            default_keys
                .iter()
                .filter(|(name, _)| part != DESKTOP_PART && !user_keys.contains_key(*name))
                .map(|(n, k)| (None, n, k)),
        );
        let mut keys_with_actions: Vec<(Key, String)> = Vec::new();
        for (line, name, keys) in actions {
            let (part, action) =
                (("part", TextValue::from(part)), ("action", TextValue::from(name.as_str())));
            if !default_keys.contains_key(name) {
                self.add_problem("problem.keys_unknown_action", vec![part, action], line);
                continue;
            }
            for key_text in key_texts(keys) {
                let key_value = ("key", TextValue::from(key_text));
                let Some(key) = Key::from_text(key_text) else {
                    self.add_problem(
                        "problem.keys_bad_key",
                        vec![part.clone(), key_value, action.clone()],
                        line,
                    );
                    continue;
                };
                match keys_with_actions.iter().find(|(k, _)| *k == key) {
                    Some((_, other_action)) if other_action != name => {
                        let other_value = ("other", TextValue::from(other_action.as_str()));
                        self.add_problem(
                            "problem.keys_twice",
                            vec![part.clone(), key_value, other_value, action.clone()],
                            line,
                        );
                    }
                    Some(_) => {}
                    None => keys_with_actions.push((key, name.clone())),
                }
            }
        }
        keys_with_actions
    }

    pub fn bar_action(&self, key: &Key) -> Option<BarAction> {
        self.bar_keys.iter().find(|(k, _)| k == key).map(|(_, action)| *action)
    }

    /// Returns the pill's action for a key, such as "mail.reply". The keys are those in the user's file, and
    /// otherwise those in `pill_keys`, which is the pill's "keys".
    pub fn pill_action(&self, pill: &str, pill_keys: Option<&Json>, key: &Key) -> Option<String> {
        let mut actions = self.actions_with_keys(pill, pill_keys?.as_object()?);
        // If two actions have the same key, one that the user has set goes before one that has the keys it
        // comes with.
        let user_keys = self.user_keys.get(pill).and_then(Json::as_object);
        actions.sort_by_key(|(action, _)| !user_keys.is_some_and(|user_keys| user_keys.contains_key(action)));
        let has_key = |keys: &[String]| keys.iter().any(|k| Key::from_text(k).as_ref() == Some(key));
        actions.into_iter().find(|(_, keys)| has_key(keys)).map(|(action, _)| action)
    }

    /// Returns all of a pill's actions with their keys, so that the pill can show them.
    pub fn pill_keys(&self, pill: &str, default_keys: Option<&Json>) -> BTreeMap<String, Vec<String>> {
        default_keys
            .and_then(Json::as_object)
            .map(|default_keys| self.actions_with_keys(pill, default_keys))
            .into_iter()
            .flatten()
            .collect()
    }

    /// Returns the keys to show when the cursor rests on a button in a pill's card. They are listed by the
    /// action of the button. It can be an action in the card, where "calendar.new" becomes "new", or a
    /// shortcut whose command calls the pill, where "capture screenshot area" becomes "screenshot:area".
    pub fn button_keys(&self, pill: &str, default_keys: Option<&Json>) -> BTreeMap<String, Vec<String>> {
        let button_action =
            |name: &str, separator: char| name.strip_prefix(pill)?.strip_prefix(separator).map(str::to_owned);
        let card_keys = self
            .pill_keys(pill, default_keys)
            .into_iter()
            .filter_map(|(action, keys)| Some((button_action(&action, '.')?, keys)));
        let pill_shortcuts =
            self.shortcuts(&BTreeSet::from([pill.to_owned()])).into_iter().filter(|s| s.pill == pill);
        let desktop_keys =
            pill_shortcuts.filter_map(|s| Some((button_action(&s.command, ' ')?.replace(' ', ":"), s.keys)));
        let mut keys_by_action = BTreeMap::new();
        for (action, keys) in card_keys.chain(desktop_keys).filter(|(_, keys)| !keys.is_empty()) {
            keys_by_action.entry(action).or_insert(keys);
        }
        keys_by_action
    }

    /// Returns every action in a part, in the part's own order.
    pub fn part_actions(&self, part: &str) -> Vec<ActionWithKeys> {
        self.default_keys
            .part_keys(part)
            .map(|default_keys| self.actions_with_keys(part, &default_keys))
            .unwrap_or_default()
    }

    /// Returns the names of the pills that have keys in their cards.
    pub fn pills_with_keys(&self) -> impl Iterator<Item = &str> {
        self.default_keys.cards.keys().map(String::as_str)
    }

    /// Returns the actions, each with the keys it has now. A key that the user has written twice is only there once.
    fn actions_with_keys(&self, part: &str, default_keys: &Object) -> Vec<ActionWithKeys> {
        let user_keys = self.user_keys.get(part).and_then(Json::as_object);
        let with_keys = |(action, default): (&String, &Json)| {
            let keys = user_keys.and_then(|user_keys| user_keys.get(action)).unwrap_or(default);
            let mut unique_keys: Vec<String> = Vec::new();
            for key in key_texts(keys).map(String::from) {
                if !unique_keys.contains(&key) {
                    unique_keys.push(key);
                }
            }
            (action.clone(), unique_keys)
        };
        default_keys.iter().map(with_keys).collect()
    }

    /// Returns the shortcuts of the bar and of the pills in `pills`. Each key is used only once, and a
    /// shortcut that the user has set goes first.
    pub fn shortcuts(&self, pills: &BTreeSet<String>) -> Vec<Shortcut> {
        let user_keys = self.user_keys.get(DESKTOP_PART).and_then(Json::as_object);
        let is_set_by_user =
            |s: &Shortcut| user_keys.is_some_and(|user_keys| user_keys.contains_key(&s.action));
        let keys_by_action: BTreeMap<_, _> = self.part_actions(DESKTOP_PART).into_iter().collect();
        let available =
            self.default_keys.desktop.iter().filter(|s| s.pill.is_empty() || pills.contains(&s.pill));
        let mut shortcuts: Vec<_> = available.cloned().collect();
        shortcuts.sort_by_key(|s| !is_set_by_user(s));
        let mut used_keys = Vec::new();
        for shortcut in &mut shortcuts {
            shortcut.keys = keys_by_action.get(&shortcut.action).cloned().unwrap_or_default();
            shortcut.keys.retain(|key| match Key::from_text(key) {
                Some(key) if !used_keys.contains(&key) => {
                    used_keys.push(key);
                    true
                }
                _ => false,
            });
        }
        // Return to the usual order, for the user interface.
        shortcuts
            .sort_by_key(|s| self.default_keys.desktop.iter().position(|default| default.action == s.action));
        shortcuts
    }

    /// Finds the keys that clash with those that the compositor uses. `has_bar_shortcuts` is whether the compositor has
    /// loaded the bar's own shortcuts. Only then are those checked.
    pub fn find_clashes(
        &self,
        pills: &BTreeSet<String>,
        compositor_keys: &[CompositorKey],
        has_bar_shortcuts: bool,
    ) -> Vec<Problem> {
        let mut clashes = Vec::new();
        let find_compositor_key = |key: &str, include_bar_keys: bool| {
            let key = Key::from_text(key)?;
            compositor_keys.iter().find(|compositor_key| {
                compositor_key.key == key && (include_bar_keys || !compositor_key.is_from_bar)
            })
        };
        let mut add_clash = |key, part: &str, action: &str, values: Vec<(&'static str, TextValue)>| {
            clashes.push(Problem {
                fixes: Vec::new(),
                key,
                values: [("part", part.into()), ("action", action.into())]
                    .into_iter()
                    .chain(values)
                    .collect(),
                file: self.path.clone(),
                line: None,
            });
        };
        for part in [BAR_PART].into_iter().chain(self.pills_with_keys().filter(|pill| pills.contains(*pill)))
        {
            for (action, keys) in self.part_actions(part) {
                for key in keys {
                    if let Some(compositor_key) = find_compositor_key(&key, true) {
                        add_clash(
                            "problem.keys_hyprland",
                            part,
                            &action,
                            vec![("key", key.into()), ("bind", compositor_key.shown_key.as_str().into())],
                        );
                    }
                }
            }
        }
        for shortcut in self.shortcuts(pills).into_iter().filter(|_| has_bar_shortcuts) {
            for key in shortcut.keys {
                let compositor_key = find_compositor_key(&key, false)
                    .filter(|compositor_key| compositor_key.command.as_ref() != Some(&shortcut.command));
                if let Some(compositor_key) = compositor_key {
                    add_clash(
                        "problem.keys_taken",
                        DESKTOP_PART,
                        &shortcut.action,
                        vec![("key", key.into()), ("does", compositor_key.description.as_str().into())],
                    );
                }
            }
        }
        clashes
    }

    /// Suggests a free key for each action whose key clashes. A key that the action comes with is tried
    /// first, and then the first one that is free. No key is suggested twice where it would clash again.
    pub fn suggest_free_keys(&self, problems: &[Problem], compositor_keys: &[CompositorKey]) -> Vec<Problem> {
        const CLASH_PROBLEMS: [&str; 4] =
            ["problem.keys_twice", "problem.keys_hidden", "problem.keys_hyprland", "problem.keys_taken"];
        let mut suggestions = Vec::<Problem>::new();
        let part_names = [BAR_PART, DESKTOP_PART].into_iter().chain(self.pills_with_keys());
        let parts: Vec<_> = part_names.map(|part| (part, self.part_actions(part))).collect();
        for problem in problems.iter().filter(|p| CLASH_PROBLEMS.contains(&p.key)) {
            let Some(action) = problem.text_value("action") else { continue };
            let problem_part = parts.iter().find(|(part, _)| problem.text_value("part") == Some(*part));
            let has_suggestion = suggestions.iter().any(|p| {
                (p.text_value("part"), p.text_value("action")) == (problem.text_value("part"), Some(action))
            });
            let Some((part, actions)) = problem_part.filter(|_| !has_suggestion) else { continue };
            let mut taken_keys: Vec<_> =
                compositor_keys.iter().map(|compositor_key| compositor_key.key.clone()).collect();
            taken_keys
                .extend(actions.iter().flat_map(|(_, keys)| keys).filter_map(|key| Key::from_text(key)));
            if *part != BAR_PART && *part != DESKTOP_PART {
                taken_keys.extend(self.bar_keys.iter().map(|(key, _)| key.clone()));
            }
            // The bar's own keys also work in a card, so they must not be the same as a card's.
            let is_in_same_card = |p: &&Problem| {
                p.text_value("part").is_some_and(|other_part| other_part == *part || other_part == BAR_PART)
            };
            taken_keys.extend(
                suggestions
                    .iter()
                    .filter(is_in_same_card)
                    .filter_map(|p| Key::from_text(p.text_value("key")?)),
            );
            let default_keys = self
                .default_keys
                .part_keys(part)
                .and_then(|actions| actions.get(action).cloned())
                .unwrap_or_default();
            let free_key = key_texts(&default_keys)
                .map(Into::into)
                .chain(possible_keys(part))
                .find(|key| Key::from_text(key).is_some_and(|key| !taken_keys.contains(&key)));
            if let Some(free_key) = free_key {
                let values =
                    vec![("part", (*part).into()), ("key", free_key.into()), ("action", action.into())];
                suggestions.push(Problem {
                    fixes: Vec::new(),
                    key: "problem.keys_free",
                    values,
                    file: self.path.clone(),
                    line: problem.line,
                });
            }
        }
        suggestions
    }

    /// Checks a request such as `{ "part": "bar", "action": "bar.left", "keys": ["Left", "a"] }`, and returns
    /// it as a change to the file: the part, and the action with its keys. An action or a key that the bar
    /// doesn't know is an error.
    pub fn read_change(&self, request: &Json) -> Result<(String, Object), String> {
        let text = |key: &str| request.get(key).and_then(Json::as_str).unwrap_or_default();
        let (part, action) = (text("part"), text("action"));
        if !self.default_keys.part_keys(part).is_some_and(|actions| actions.contains_key(action)) {
            return Err(format!("\"{part}\" has no action \"{action}\""));
        }
        let keys = request.get("keys").and_then(Json::as_array).ok_or("which keys? (\"keys\", a list)")?;
        if let Some(unknown_key) = keys.iter().find(|key| key.as_str().and_then(Key::from_text).is_none()) {
            return Err(format!("{unknown_key} isn't a key the bar knows"));
        }
        // Without these keys, the bar couldn't be used from the keyboard.
        if part == BAR_PART && keys.is_empty() {
            return Err(format!("\"{action}\" has to have a key"));
        }
        Ok((part.into(), [(action.to_owned(), json!(keys))].into_iter().collect()))
    }
}

/// Adds vim's h, j, k and l to the arrow keys in the user's file, or removes them. Only the actions that the
/// file has are changed, because the preset takes care of the others. Returns `None` if there is nothing to
/// change.
pub fn with_vim_keys(src: &str, is_on: bool) -> Option<String> {
    let user_keys = config::read_object(src).ok()?;
    let bar_part = user_keys.get(BAR_PART)?.as_object()?;
    let mut changes = Object::new();
    for (action, vim_key) in [("bar.left", "h"), ("bar.down", "j"), ("bar.up", "k"), ("bar.right", "l")] {
        let Some(current_keys) = bar_part.get(action) else { continue };
        let mut keys: Vec<_> = key_texts(current_keys).collect();
        if is_on == keys.contains(&vim_key) {
            continue;
        }
        if is_on {
            keys.push(vim_key);
        } else if keys.len() > 1 {
            keys.retain(|key| *key != vim_key);
        }
        changes.insert(action.into(), json!(keys));
    }
    if changes.is_empty() { None } else { edit::change_object(src, BAR_PART, &changes) }
}

/// Returns the keys to try when looking for a free one. For the bar's own keys, letters are left out, because
/// they are typed into text fields in a card.
fn possible_keys(part: &str) -> impl Iterator<Item = String> {
    let uses_function_keys = part == BAR_PART;
    let modifier = if part == DESKTOP_PART { "Super+" } else { "" };
    let keys = move || -> Box<dyn Iterator<Item = String>> {
        if uses_function_keys {
            Box::new((1..=12).map(|n| format!("F{n}")))
        } else {
            Box::new(('a'..='z').map(Into::into))
        }
    };
    keys()
        .map(move |key| format!("{modifier}{key}"))
        .chain(keys().map(move |key| format!("{modifier}Shift+{key}")))
}

/// Reads a single key or a list of keys.
fn key_texts(keys: &Json) -> impl Iterator<Item = &str> {
    let list = keys.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(keys));
    list.iter().filter_map(Json::as_str)
}
