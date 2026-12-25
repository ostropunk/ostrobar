//! Describes the keys for a pill that manages the bar. Each part of `keys.json` gets names in the user's
//! language, and what is wrong with it.

use crate::{
    keys::{BAR_PART, DESKTOP_PART},
    loaded_settings::LoadedSettings,
    pill_settings::PillTexts,
    problem::{Problem, TextValue},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct KeysPart {
    pub part: String,
    /// The pill's name. It is empty for the bar's own parts.
    pub title: String,
    pub actions: Vec<ActionKeys>,
}

#[derive(Debug, Serialize)]
pub struct ActionKeys {
    pub action: String,
    pub label: String,
    pub keys: Vec<String>,
    /// Descriptions of what is wrong with the action's keys.
    pub problems: Vec<String>,
}

/// Describes all parts. `pills` are the pills that are there. `has_desktop_shortcuts` is whether there is a compositor that
/// takes the bar's shortcuts.
pub fn describe_parts(
    loaded_settings: &LoadedSettings,
    pills: &BTreeSet<String>,
    problems: &[Problem],
    has_desktop_shortcuts: bool,
) -> Vec<KeysPart> {
    let names = ActionNames::new(loaded_settings);
    let problem_texts = |part: &str, action: &str| {
        let action_problems = problems
            .iter()
            .filter(|p| (p.text_value("part"), p.text_value("action")) == (Some(part), Some(action)));
        action_problems.map(|p| loaded_settings.language.describe_problem(p)).collect()
    };
    let describe_action = |part: &str, (action, keys): (String, Vec<String>)| ActionKeys {
        label: names.action_name(&action),
        problems: problem_texts(part, &action),
        action,
        keys,
    };
    let describe_part = |part: &str, title: String, actions: Vec<(String, Vec<String>)>| KeysPart {
        part: part.into(),
        title,
        actions: actions.into_iter().map(|action| describe_action(part, action)).collect(),
    };
    let available_actions: BTreeSet<_> =
        loaded_settings.keys.shortcuts(pills).into_iter().map(|shortcut| shortcut.action).collect();
    let mut shortcuts = loaded_settings.keys.part_actions(DESKTOP_PART);
    shortcuts.retain(|(action, _)| available_actions.contains(action));
    let mut parts = Vec::new();
    if has_desktop_shortcuts {
        parts.push(describe_part(DESKTOP_PART, String::new(), shortcuts));
    }
    parts.push(describe_part(BAR_PART, String::new(), loaded_settings.keys.part_actions(BAR_PART)));
    let cards = loaded_settings.keys.pills_with_keys().filter(|pill| pills.contains(*pill));
    parts.extend(
        cards.map(|pill| describe_part(pill, names.pill_name(pill), loaded_settings.keys.part_actions(pill))),
    );
    parts
}

/// Returns the name of one of the bar's commands. It is empty if no shortcut runs that command.
pub fn command_name(loaded_settings: &LoadedSettings, command: &str) -> String {
    let pills: BTreeSet<_> = loaded_settings.folders.pill_names().into_iter().collect();
    let shortcuts = loaded_settings.keys.shortcuts(&pills);
    let shortcut = shortcuts.iter().find(|s| s.command == command);
    shortcut.map(|s| ActionNames::new(loaded_settings).action_name(&s.action)).unwrap_or_default()
}

/// Finds the names of the actions. The name of "mail.replyAll" is the text `key_reply_all` in the language
/// files of the mail pill.
struct ActionNames<'a> {
    loaded_settings: &'a LoadedSettings,
    pill_texts: std::cell::RefCell<BTreeMap<String, PillTexts>>,
}

impl<'a> ActionNames<'a> {
    fn new(loaded_settings: &'a LoadedSettings) -> Self {
        Self { loaded_settings, pill_texts: Default::default() }
    }

    fn action_name(&self, action: &str) -> String {
        let (part, name) = action.split_once('.').unwrap_or((BAR_PART, action));
        let mut text_key = String::from("key_");
        for character in name.chars() {
            if character.is_uppercase() {
                text_key.push('_');
            }
            text_key.extend(character.to_lowercase());
        }
        match part {
            "mode" => self.loaded_settings.language.t("key_mode", &[("mode", TextValue::from(name))]),
            BAR_PART => self.loaded_settings.language.t(&text_key, &[]),
            pill => self.pill_text(pill, &text_key).unwrap_or_else(|| action.into()),
        }
    }

    fn pill_name(&self, pill: &str) -> String {
        self.pill_text(pill, "pill_name").unwrap_or_else(|| pill.into())
    }

    fn pill_text(&self, pill: &str, key: &str) -> Option<String> {
        let mut texts_by_pill = self.pill_texts.borrow_mut();
        let texts = texts_by_pill.entry(pill.into()).or_insert_with(|| {
            let folders = self.loaded_settings.folders.pill_folders(pill);
            let folder = folders.iter().find(|f| f.is_dir()).unwrap_or(&folders[1]);
            PillTexts::read_folder(folder, &self.loaded_settings.language.code)
        });
        texts.text(key)
    }
}
