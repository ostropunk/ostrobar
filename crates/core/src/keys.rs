//! Which key does what: the user's `keys.json`, the same file as the QML bar's, over a preset (`keys/`) and what each
//! pill comes with. An action that isn't in it has the keys it comes with; `[]` is none.

use crate::programs::quoted;
use crate::{
    Object, config, edit,
    folders::{self, Folders},
    pills,
    problem::{Problem, Say},
    text,
};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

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

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, act)| *act == self).map_or("", |(name, _)| name)
    }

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

/// The parts of the file that aren't a pill's.
pub const BAR: &str = "bar";
/// Those that work anywhere on the desktop: the compositor has them. Called as the QML bar does.
pub const DESKTOP: &str = "hyprland";
/// What a file that isn't there yet starts as.
pub const NEW: &str =
    "// Your own keys for the bar, over those it comes with: docs/reference/keys.md.\n{\n}\n";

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

    /// As it's written in the file ("Super+Shift+r", "PageUp"); none for one the bar can't know. `name`, `typed` and `held` as
    /// in [`Self::pressed`].
    pub fn spelling(name: &str, typed: Option<char>, held: Held) -> Option<String> {
        let key = Self::pressed(name, typed, held);
        let mut last = key.0.as_str();
        for held in MODIFIERS {
            last = last.strip_prefix(held).and_then(|rest| rest.strip_prefix('+')).unwrap_or(last);
        }
        let before = &key.0[..key.0.len() - last.len()];
        let last = match last {
            "pageup" => "PageUp".into(),
            "pagedown" => "PageDown".into(),
            _ if last.starts_with("xf86") => name.to_owned(),
            _ if last.chars().count() == 1 => last.to_owned(),
            _ => last[..1].to_uppercase() + &last[1..],
        };
        let spelt = format!("{before}{last}");
        (Self::written(&spelt)? == key).then_some(spelt)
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

/// One that works anywhere on the desktop: the compositor has it, and runs the bar's command.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Shortcut {
    #[serde(skip)]
    pub action: String,
    /// The pill it's for; "" for the bar's own.
    #[serde(skip)]
    pub pill: String,
    pub keys: Vec<String>,
    /// `ostrobar` and this: "launcher toggle".
    #[serde(rename = "call")]
    pub command: String,
    /// On the lock screen too.
    #[serde(default)]
    pub locked: bool,
    /// Again and again while it's held.
    #[serde(default)]
    pub repeating: bool,
    /// It opens a menu of the apps: the set-up gives it to Hyprland's own example as that.
    #[serde(default)]
    pub menu: bool,
}

/// All there can be a key for, with the keys it comes with.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub bar: Object,
    /// Each pill's, in its card.
    pub cards: BTreeMap<String, Object>,
    pub desktop: Vec<Shortcut>,
}

impl Known {
    /// `modes`: the names of the user's.
    pub fn read<'a>(folders: &Folders, vim: bool, modes: impl Iterator<Item = &'a String>) -> Self {
        let file = |path: &Path| {
            let text = folders::read(path).ok().flatten()?;
            config::object(&text).map_err(|e| log::warn!("{}: line {}", path.display(), e.line)).ok()
        };
        let preset = file(&folders.preset_keys(vim)).unwrap_or_default();
        let bar = preset.get(BAR).and_then(Json::as_object).cloned().unwrap_or_default();
        let mut desktop = shortcuts("", file(&folders.desktop_keys()).unwrap_or_default());
        desktop.extend(modes.map(|mode| Shortcut {
            action: format!("mode.{mode}"),
            pill: String::new(),
            keys: Vec::new(),
            command: format!("mode toggle {}", quoted(mode)),
            locked: false,
            repeating: false,
            menu: false,
        }));
        let mut cards = BTreeMap::new();
        for pill in folders.pills() {
            let about = pills::about(folders, &pill);
            if let Some(keys) = about.get("keys").and_then(Json::as_object).filter(|keys| !keys.is_empty()) {
                cards.insert(pill.clone(), keys.clone());
            }
            desktop.extend(shortcuts(
                &pill,
                about.get(DESKTOP).and_then(Json::as_object).cloned().unwrap_or_default(),
            ));
        }
        Self { bar, cards, desktop }
    }

    /// The actions of a part of the file, each with its keys.
    fn part(&self, part: &str) -> Option<Object> {
        match part {
            BAR => Some(self.bar.clone()),
            DESKTOP => Some(self.desktop.iter().map(|s| (s.action.clone(), json!(s.keys))).collect()),
            pill => self.cards.get(pill).cloned(),
        }
    }
}

fn shortcuts(pill: &str, all: Object) -> Vec<Shortcut> {
    let one = |(action, about)| {
        let read: Result<Shortcut, _> = serde_json::from_value(about);
        let read = read.map_err(|e| log::warn!("the shortcut \"{action}\": {e}")).ok()?;
        Some(Shortcut { action, pill: pill.into(), ..read })
    };
    all.into_iter().filter_map(one).collect()
}

/// A key the compositor has for something else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    pub key: Key,
    /// As it's shown ("Super+Q").
    pub shown: String,
    pub does: String,
    /// This bar's command it runs, if it does.
    pub command: Option<String>,
    /// It's one of the bar's own ([`Shortcut`]).
    pub ours: bool,
}

/// The keys as they are now.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    yours: Object,
    known: Known,
    bar: Vec<(Key, Act)>,
    path: PathBuf,
    pub problems: Vec<Problem>,
}

/// An action of a part, with its keys as they're written.
type Keyed = (String, Vec<String>);

impl Keys {
    /// `yours` as text (nothing: no file). A file that can't be read leaves the keys as they were.
    pub fn read(&mut self, yours: &str, known: Known, path: &Path) {
        (self.known, self.path, self.problems) = (known, path.into(), Vec::new());
        let mut broken = None;
        if yours.trim().is_empty() {
            self.yours = Object::new();
        } else {
            match config::object(yours) {
                Ok(object) => self.yours = object,
                Err(mistake) => broken = Some(mistake.line),
            }
        }
        let parts: Vec<_> = self.yours.keys().cloned().collect();
        for part in &parts {
            if self.known.part(part).is_none() || !self.yours[part].is_object() {
                self.wrong(
                    "problem.keys_unknown_part",
                    vec![("part", part.as_str().into())],
                    text::line_within(yours, &[part]),
                );
            }
        }
        let bar = self.check(BAR, yours);
        self.bar = bar.into_iter().filter_map(|(key, action)| Some((key, Act::named(&action)?))).collect();
        let others: Vec<_> =
            parts.iter().filter(|part| *part != BAR && self.yours[*part].is_object()).collect();
        for part in others {
            for (key, action) in self.check(part, yours) {
                // (one it comes with is meant to be: in a card that's opened with the mouse it goes first)
                let own = self.known.part(part).and_then(|all| all.get(&action).cloned()).unwrap_or_default();
                let nav =
                    self.bar.iter().find(|(k, _)| *k == key && part != DESKTOP).map(|(_, act)| act.name());
                if let Some(other) =
                    nav.filter(|_| !texts(&own).any(|k| Key::written(k).as_ref() == Some(&key)))
                {
                    let values = vec![
                        ("part", part.as_str().into()),
                        ("key", key.0.as_str().into()),
                        ("action", action.as_str().into()),
                        ("other", other.into()),
                    ];
                    self.wrong("problem.keys_hidden", values, text::line_within(yours, &[part, &action]));
                }
            }
        }
        if let Some(line) = broken {
            // (what's checked is what was there before)
            self.problems.clear();
            self.wrong("problem.keys_unreadable", Vec::new(), Some(line));
        }
    }

    fn wrong(&mut self, key: &'static str, values: Vec<(&'static str, Say)>, line: Option<usize>) {
        self.problems.push(Problem { key, values, file: self.path.clone(), line, fixes: Vec::new() });
    }

    /// A part's keys, each with what it does: of two with the same, the first in the file gets it. What's wrong is said.
    fn check(&mut self, part: &str, src: &str) -> Vec<(Key, String)> {
        let known = self.known.part(part).unwrap_or_default();
        let yours = self.yours.get(part).and_then(Json::as_object).cloned().unwrap_or_default();
        let mut all: Vec<_> =
            yours.iter().map(|(name, keys)| (text::line_within(src, &[part, name]), name, keys)).collect();
        all.sort_by_key(|(line, ..)| *line);
        // (the desktop's go with their pills: whether they're there isn't known here)
        all.extend(
            known
                .iter()
                .filter(|(name, _)| part != DESKTOP && !yours.contains_key(*name))
                .map(|(n, k)| (None, n, k)),
        );
        let mut out: Vec<(Key, String)> = Vec::new();
        for (line, name, keys) in all {
            let (part, action) = (("part", Say::from(part)), ("action", Say::from(name.as_str())));
            if !known.contains_key(name) {
                self.wrong("problem.keys_unknown_action", vec![part, action], line);
                continue;
            }
            for written in texts(keys) {
                let said = ("key", Say::from(written));
                let Some(key) = Key::written(written) else {
                    self.wrong("problem.keys_bad_key", vec![part.clone(), said, action.clone()], line);
                    continue;
                };
                match out.iter().find(|(k, _)| *k == key) {
                    Some((_, other)) if other != name => {
                        let other = ("other", Say::from(other.as_str()));
                        self.wrong(
                            "problem.keys_twice",
                            vec![part.clone(), said, other, action.clone()],
                            line,
                        );
                    }
                    Some(_) => {}
                    None => out.push((key, name.clone())),
                }
            }
        }
        out
    }

    pub fn act(&self, key: &Key) -> Option<Act> {
        self.bar.iter().find(|(k, _)| k == key).map(|(_, act)| *act)
    }

    /// One of a pill's own ("mail.reply"), as the user's file has it, else as the pill does (its "keys").
    pub fn of_pill(&self, pill: &str, own: Option<&Json>, key: &Key) -> Option<String> {
        let mut all = self.keyed(pill, own?.as_object()?);
        // (a key of the user's goes before one that comes with another action)
        let yours = self.yours.get(pill).and_then(Json::as_object);
        all.sort_by_key(|(action, _)| !yours.is_some_and(|yours| yours.contains_key(action)));
        let is = |keys: &[String]| keys.iter().any(|k| Key::written(k).as_ref() == Some(key));
        all.into_iter().find(|(_, keys)| is(keys)).map(|(action, _)| action)
    }

    /// All of a pill's own, for it to show.
    pub fn all_of_pill(&self, pill: &str, own: Option<&Json>) -> BTreeMap<String, Vec<String>> {
        own.and_then(Json::as_object).map(|own| self.keyed(pill, own)).into_iter().flatten().collect()
    }

    /// The keys of what a pill's card can do, by the action of its button: one of its card's own ("calendar.new" → "new"),
    /// or one the desktop has that calls it ("capture shot area" → "shot:area"). Shown when the pointer rests on it.
    pub fn tips(&self, pill: &str, own: Option<&Json>) -> BTreeMap<String, Vec<String>> {
        let ours = |name: &str, after: char| name.strip_prefix(pill)?.strip_prefix(after).map(str::to_owned);
        let card = self
            .all_of_pill(pill, own)
            .into_iter()
            .filter_map(|(action, keys)| Some((ours(&action, '.')?, keys)));
        let desktop =
            self.shortcuts(&BTreeSet::from([pill.to_owned()])).into_iter().filter(|s| s.pill == pill);
        let desktop = desktop.filter_map(|s| Some((ours(&s.command, ' ')?.replace(' ', ":"), s.keys)));
        let mut tips = BTreeMap::new();
        for (action, keys) in card.chain(desktop).filter(|(_, keys)| !keys.is_empty()) {
            tips.entry(action).or_insert(keys);
        }
        tips
    }

    /// Every action of a part, in its own order.
    pub fn of_part(&self, part: &str) -> Vec<Keyed> {
        self.known.part(part).map(|own| self.keyed(part, &own)).unwrap_or_default()
    }

    /// The pills that have keys in their cards.
    pub fn cards(&self) -> impl Iterator<Item = &str> {
        self.known.cards.keys().map(String::as_str)
    }

    fn keyed(&self, part: &str, own: &Object) -> Vec<Keyed> {
        let yours = self.yours.get(part).and_then(Json::as_object);
        let keys = |(action, own): (&String, &Json)| {
            let keys = yours.and_then(|yours| yours.get(action)).unwrap_or(own);
            (action.clone(), texts(keys).map(Into::into).collect())
        };
        own.iter().map(keys).collect()
    }

    /// The desktop's, of the bar and these pills. Each key once: the user's first.
    pub fn shortcuts(&self, pills: &BTreeSet<String>) -> Vec<Shortcut> {
        let yours = self.yours.get(DESKTOP).and_then(Json::as_object);
        let is_yours = |s: &Shortcut| yours.is_some_and(|yours| yours.contains_key(&s.action));
        let keys: BTreeMap<_, _> = self.of_part(DESKTOP).into_iter().collect();
        let there = self.known.desktop.iter().filter(|s| s.pill.is_empty() || pills.contains(&s.pill));
        let mut all: Vec<_> = there.cloned().collect();
        all.sort_by_key(|s| !is_yours(s));
        let mut seen = Vec::new();
        for one in &mut all {
            one.keys = keys.get(&one.action).cloned().unwrap_or_default();
            one.keys.retain(|key| match Key::written(key) {
                Some(key) if !seen.contains(&key) => {
                    seen.push(key);
                    true
                }
                _ => false,
            });
        }
        // (as they're known, for who shows them)
        all.sort_by_key(|s| self.known.desktop.iter().position(|known| known.action == s.action));
        all
    }

    /// What's wrong beside what the compositor has. `loaded`: it has the bar's own too.
    pub fn clashes(&self, pills: &BTreeSet<String>, elsewhere: &[Elsewhere], loaded: bool) -> Vec<Problem> {
        let mut out = Vec::new();
        let find = |key: &str, ours: bool| {
            let key = Key::written(key)?;
            elsewhere.iter().find(|one| one.key == key && (ours || !one.ours))
        };
        let mut say = |key, part: &str, action: &str, values: Vec<(&'static str, Say)>| {
            out.push(Problem {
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
        for part in [BAR].into_iter().chain(self.cards().filter(|pill| pills.contains(*pill))) {
            for (action, keys) in self.of_part(part) {
                for key in keys {
                    if let Some(one) = find(&key, true) {
                        say(
                            "problem.keys_hyprland",
                            part,
                            &action,
                            vec![("key", key.into()), ("bind", one.shown.as_str().into())],
                        );
                    }
                }
            }
        }
        for one in self.shortcuts(pills).into_iter().filter(|_| loaded) {
            for key in one.keys {
                let other = find(&key, false).filter(|other| other.command.as_ref() != Some(&one.command));
                if let Some(other) = other {
                    say(
                        "problem.keys_taken",
                        DESKTOP,
                        &one.action,
                        vec![("key", key.into()), ("does", other.does.as_str().into())],
                    );
                }
            }
        }
        out
    }

    /// For each action whose key clashes, one that's free: of its own, else the first there is. Another for each.
    pub fn free(&self, problems: &[Problem], elsewhere: &[Elsewhere]) -> Vec<Problem> {
        const CLASHES: [&str; 4] =
            ["problem.keys_twice", "problem.keys_hidden", "problem.keys_hyprland", "problem.keys_taken"];
        let mut out = Vec::<Problem>::new();
        let all = [BAR, DESKTOP].into_iter().chain(self.cards());
        let parts: Vec<_> = all.map(|part| (part, self.of_part(part))).collect();
        for problem in problems.iter().filter(|p| CLASHES.contains(&p.key)) {
            let Some(action) = problem.value("action") else { continue };
            let its = parts.iter().find(|(part, _)| problem.value("part") == Some(*part));
            let is_said = out
                .iter()
                .any(|p| (p.value("part"), p.value("action")) == (problem.value("part"), Some(action)));
            let Some((part, keyed)) = its.filter(|_| !is_said) else { continue };
            let mut taken: Vec<_> = elsewhere.iter().map(|one| one.key.clone()).collect();
            taken.extend(keyed.iter().flat_map(|(_, keys)| keys).filter_map(|key| Key::written(key)));
            if *part != BAR && *part != DESKTOP {
                taken.extend(self.bar.iter().map(|(key, _)| key.clone()));
            }
            // (the bar's keys hold in a card too)
            let is_near = |p: &&Problem| p.value("part").is_some_and(|its| its == *part || its == BAR);
            taken.extend(out.iter().filter(is_near).filter_map(|p| Key::written(p.value("key")?)));
            let own = self.known.part(part).and_then(|all| all.get(action).cloned()).unwrap_or_default();
            let free = texts(&own)
                .map(Into::into)
                .chain(candidates(part))
                .find(|key| Key::written(key).is_some_and(|key| !taken.contains(&key)));
            if let Some(free) = free {
                let values = vec![("part", (*part).into()), ("key", free.into()), ("action", action.into())];
                out.push(Problem {
                    fixes: Vec::new(),
                    key: "problem.keys_free",
                    values,
                    file: self.path.clone(),
                    line: problem.line,
                });
            }
        }
        out
    }

    /// `{ "part": "bar", "action": "bar.left", "keys": ["Left", "a"] }`, as a change to the file: only actions and keys the bar
    /// knows.
    pub fn change(&self, data: &Json) -> Result<(String, Object), String> {
        let text = |key: &str| data.get(key).and_then(Json::as_str).unwrap_or_default();
        let (part, action) = (text("part"), text("action"));
        if !self.known.part(part).is_some_and(|all| all.contains_key(action)) {
            return Err(format!("\"{part}\" has no action \"{action}\""));
        }
        let keys = data.get("keys").and_then(Json::as_array).ok_or("which keys? (\"keys\", a list)")?;
        if let Some(bad) = keys.iter().find(|key| key.as_str().and_then(Key::written).is_none()) {
            return Err(format!("{bad} isn't a key the bar knows"));
        }
        // (the bar can't be used with the keyboard without)
        if part == BAR && keys.is_empty() {
            return Err(format!("\"{action}\" has to have a key"));
        }
        Ok((part.into(), [(action.to_owned(), json!(keys))].into_iter().collect()))
    }
}

/// vim's h, j, k and l as the arrows, or not any more, where the user's file has those of its own: elsewhere the preset has them.
/// None: nothing to change.
pub fn with_vim(src: &str, on: bool) -> Option<String> {
    let yours = config::object(src).ok()?;
    let bar = yours.get(BAR)?.as_object()?;
    let mut changes = Object::new();
    for (action, vim) in [("bar.left", "h"), ("bar.down", "j"), ("bar.up", "k"), ("bar.right", "l")] {
        let Some(now) = bar.get(action) else { continue };
        let mut keys: Vec<_> = texts(now).collect();
        if on == keys.contains(&vim) {
            continue;
        }
        if on {
            keys.push(vim);
        } else if keys.len() > 1 {
            keys.retain(|key| *key != vim);
        }
        changes.insert(action.into(), json!(keys));
    }
    if changes.is_empty() { None } else { edit::members(src, BAR, &changes) }
}

/// Where a free key is looked for: the bar's navigation has no letters, which are typed into a card's field.
fn candidates(part: &str) -> impl Iterator<Item = String> {
    let functions = part == BAR;
    let before = if part == DESKTOP { "Super+" } else { "" };
    let keys = move || -> Box<dyn Iterator<Item = String>> {
        if functions {
            Box::new((1..=12).map(|n| format!("F{n}")))
        } else {
            Box::new(('a'..='z').map(Into::into))
        }
    };
    keys()
        .map(move |key| format!("{before}{key}"))
        .chain(keys().map(move |key| format!("{before}Shift+{key}")))
}

/// A key, or a list of them.
fn texts(keys: &Json) -> impl Iterator<Item = &str> {
    let list = keys.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(keys));
    list.iter().filter_map(Json::as_str)
}
