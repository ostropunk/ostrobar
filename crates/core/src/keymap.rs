//! Describes the keys for a pill that manages the bar. Each part of `keys.json` gets names in the user's
//! language, and what is wrong with it.

use crate::{
    about::Words,
    keys::{BAR, DESKTOP},
    problem::{Problem, Say},
    setup::Setup,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct Part {
    pub part: String,
    /// The pill's name. It is empty for the bar's own parts.
    pub title: String,
    pub actions: Vec<Action>,
}

#[derive(Debug, Serialize)]
pub struct Action {
    pub action: String,
    pub label: String,
    pub keys: Vec<String>,
    /// Descriptions of what is wrong with the action's keys.
    pub wrong: Vec<String>,
}

/// Describes all parts. `pills` are the pills that are there. `desktop` is whether there is a compositor that
/// takes the bar's shortcuts.
pub fn parts(setup: &Setup, pills: &BTreeSet<String>, problems: &[Problem], desktop: bool) -> Vec<Part> {
    let names = Names::new(setup);
    let wrong = |part: &str, action: &str| {
        let its =
            problems.iter().filter(|p| (p.value("part"), p.value("action")) == (Some(part), Some(action)));
        its.map(|p| setup.language.problem(p)).collect()
    };
    let one = |part: &str, (action, keys): (String, Vec<String>)| Action {
        label: names.of(&action),
        wrong: wrong(part, &action),
        action,
        keys,
    };
    let part = |part: &str, title: String, all: Vec<(String, Vec<String>)>| Part {
        part: part.into(),
        title,
        actions: all.into_iter().map(|keyed| one(part, keyed)).collect(),
    };
    let there: BTreeSet<_> = setup.keys.shortcuts(pills).into_iter().map(|one| one.action).collect();
    let mut shortcuts = setup.keys.of_part(DESKTOP);
    shortcuts.retain(|(action, _)| there.contains(action));
    let mut out = Vec::new();
    if desktop {
        out.push(part(DESKTOP, String::new(), shortcuts));
    }
    out.push(part(BAR, String::new(), setup.keys.of_part(BAR)));
    let cards = setup.keys.cards().filter(|pill| pills.contains(*pill));
    out.extend(cards.map(|pill| part(pill, names.pill(pill), setup.keys.of_part(pill))));
    out
}

/// Returns the name of one of the bar's commands. It is empty if no shortcut runs that command.
pub fn called(setup: &Setup, command: &str) -> String {
    let all: BTreeSet<_> = setup.folders.pills().into_iter().collect();
    let shortcuts = setup.keys.shortcuts(&all);
    let its = shortcuts.iter().find(|s| s.command == command);
    its.map(|s| Names::new(setup).of(&s.action)).unwrap_or_default()
}

/// Finds the names of the actions. The name of "mail.replyAll" is the text `key_reply_all` in the language
/// files of the mail pill.
struct Names<'a> {
    setup: &'a Setup,
    words: std::cell::RefCell<BTreeMap<String, Words>>,
}

impl<'a> Names<'a> {
    fn new(setup: &'a Setup) -> Self {
        Self { setup, words: Default::default() }
    }

    fn of(&self, action: &str) -> String {
        let (whose, what) = action.split_once('.').unwrap_or((BAR, action));
        let mut key = String::from("key_");
        for c in what.chars() {
            if c.is_uppercase() {
                key.push('_');
            }
            key.extend(c.to_lowercase());
        }
        match whose {
            "mode" => self.setup.language.t("key_mode", &[("mode", Say::from(what))]),
            BAR => self.setup.language.t(&key, &[]),
            pill => self.word(pill, &key).unwrap_or_else(|| action.into()),
        }
    }

    fn pill(&self, pill: &str) -> String {
        self.word(pill, "pill_name").unwrap_or_else(|| pill.into())
    }

    fn word(&self, pill: &str, key: &str) -> Option<String> {
        let mut all = self.words.borrow_mut();
        let words = all.entry(pill.into()).or_insert_with(|| {
            let folders = self.setup.folders.pill(pill);
            let folder = folders.iter().find(|f| f.is_dir()).unwrap_or(&folders[1]);
            Words::in_folder(folder, &self.setup.language.code)
        });
        words.of(key)
    }
}
