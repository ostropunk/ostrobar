//! Finds what is wrong in the pills' entries in the user's config, and how to correct it. The bar makes the
//! correction when the user agrees to it.

use crate::{
    Object, edit, folders,
    loaded_settings::LoadedSettings,
    pills,
    problem::{Problem, TextValue},
    rows::{self, PillNames},
};
use serde_json::{Value as Json, json};

/// The settings that any pill's entry can have. They belong to the box or to the bar, not to the pill.
const COMMON_SETTINGS: [&str; 8] =
    ["hiddenByCards", "anchor", "cardsOpenTowards", "hideFirst", "opensAs", "sideText", "dateTime", "units"];

/// What can be done about a problem.
#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    /// Corrects the name of a setting in one entry.
    RenameSetting { pill: String, entry_settings: Object, from: String, to: String },
    /// Gives one entry a value for the setting that tells it apart from the others.
    SetValue { pill: String, entry_settings: Object, key: String, value: String },
    /// Moves a pill that is written beside the bar into this row.
    MoveToRow { pill: String, row: String },
    /// Moves the settings of a pill that is written beside the bar into the entry that it already has on the
    /// bar.
    MergeIntoEntry { pill: String },
    /// Removes a pill that is written beside the bar.
    RemovePill { pill: String },
    /// Opens the pill's page in the settings, where the user makes the correction.
    OpenSettings { pill: String, instance: String },
}

impl Fix {
    /// Returns the text of the button, as a key in the language files and its values.
    pub fn button_text(&self) -> (&'static str, Vec<(&'static str, TextValue)>) {
        match self {
            Self::RenameSetting { to, .. } => ("fix.rename", vec![("setting", to.as_str().into())]),
            Self::SetValue { key, value, .. } => {
                ("fix.set", vec![("setting", key.as_str().into()), ("value", value.as_str().into())])
            }
            Self::MoveToRow { .. } => ("fix.place", Vec::new()),
            Self::MergeIntoEntry { pill } => ("fix.merge", vec![("pill", pill.as_str().into())]),
            Self::RemovePill { .. } => ("fix.remove", Vec::new()),
            Self::OpenSettings { .. } => ("fix.settings", Vec::new()),
        }
    }

    /// Returns the config's text with the correction made. `all_settings` is the whole config with the defaults.
    /// Returns `None` if the entry no longer exists, or if the user has to make the correction.
    pub fn apply(&self, src: &str, defaults: &str, all_settings: &Object) -> Option<String> {
        match self {
            Self::RenameSetting { pill, entry_settings: own, from, to } => {
                edit::rename_setting(src, pill, own, from, to)
            }
            Self::SetValue { pill, entry_settings: own, key, value } => {
                let changes = [(key.clone(), json!(value))].into_iter().collect();
                edit::change_pill(src, defaults, pill, Some(own), &changes)
            }
            Self::MoveToRow { pill, row } => {
                edit::move_into_row(src, defaults, all_settings, &row.split('/').collect::<Vec<_>>(), pill)
            }
            Self::MergeIntoEntry { pill } => {
                let pill_settings = crate::config::read_object(src).ok()?.get(pill)?.as_object()?.clone();
                edit::change_pill(&edit::set_value(src, pill, None)?, defaults, pill, None, &pill_settings)
            }
            Self::RemovePill { pill } => edit::set_value(src, pill, None),
            Self::OpenSettings { .. } => None,
        }
    }
}

/// Returns the problems found while reading the setup, followed by those in the entries.
pub fn problems(loaded_settings: &LoadedSettings) -> Vec<Problem> {
    let path = loaded_settings.config.user_path();
    let src = folders::read_file(path).ok().flatten().unwrap_or_default();
    let mut problems: Vec<_> = loaded_settings
        .problems
        .iter()
        .map(|problem| as_misplaced_pill_problem(loaded_settings, &src, problem))
        .collect();
    let entries = rows::all_entries(loaded_settings.config.user_settings());
    let pill_names: PillNames = entries.iter().map(|(pill, _)| pill.clone()).collect();
    for pill in pill_names {
        // Nothing is known about a pill that doesn't exist, and that problem is already reported.
        let pill_config = pills::read_pill_config(&loaded_settings.folders, &pill);
        let known_settings =
            pill_config.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let pill_entries: Vec<_> = entries
            .iter()
            .filter(|(name, _)| *name == pill)
            .map(|(_, entry_settings)| entry_settings)
            .collect();
        let mut add_problem =
            |key, entry_settings: &Object, mut values: Vec<(&'static str, TextValue)>, fixes| {
                values.push(("pill", pill.as_str().into()));
                let line = edit::line_of_entry(&src, &pill, entry_settings);
                problems.push(Problem { key, values, file: path.into(), line, fixes });
            };
        for entry_settings in &pill_entries {
            let is_unknown = |key: &&String| {
                !known_settings.contains_key(*key) && !COMMON_SETTINGS.contains(&key.as_str())
            };
            for key in entry_settings.keys().filter(|_| !known_settings.is_empty()).filter(is_unknown) {
                let nearest_setting = nearest_name(
                    key,
                    known_settings.keys().filter(|known_name| !entry_settings.contains_key(*known_name)),
                );
                let fix = nearest_setting.map(|correct_name| Fix::RenameSetting {
                    pill: pill.clone(),
                    entry_settings: (*entry_settings).clone(),
                    from: key.clone(),
                    to: correct_name.clone(),
                });
                add_problem(
                    "problem.entry_unknown",
                    entry_settings,
                    vec![("setting", key.as_str().into())],
                    fix.into_iter().collect(),
                );
            }
        }
        let Some(key) = pill_config.get("idSetting").and_then(Json::as_str) else { continue };
        let id_of = |entry_settings: &Object| {
            entry_settings.get(key).and_then(Json::as_str).unwrap_or_default().trim().to_owned()
        };
        let mut taken_ids: PillNames =
            pill_entries.iter().map(|entry_settings| id_of(entry_settings)).collect();
        let mut seen_ids = PillNames::new();
        for entry_settings in &pill_entries {
            let current_id = id_of(entry_settings);
            if !current_id.is_empty() && seen_ids.insert(current_id.clone()) {
                continue;
            }
            let Some(value) = (1..).map(|n| n.to_string()).find(|value| !taken_ids.contains(value)) else {
                break;
            };
            taken_ids.insert(value.clone());
            let fix = Fix::SetValue {
                pill: pill.clone(),
                entry_settings: (*entry_settings).clone(),
                key: key.into(),
                value,
            };
            let problem_key =
                if current_id.is_empty() { "problem.entry_without" } else { "problem.entry_twice" };
            add_problem(
                problem_key,
                entry_settings,
                vec![("setting", key.into()), ("value", current_id.as_str().into())],
                vec![fix],
            );
        }
    }
    problems
}

/// Changes the problem of an unknown setting if the setting is the name of a pill. Settings for a pill have
/// no effect beside the bar's rows, and it is more helpful to say that than that the bar has no such setting.
fn as_misplaced_pill_problem(loaded_settings: &LoadedSettings, src: &str, problem: &Problem) -> Problem {
    let name = problem.text_value("setting").filter(|_| problem.key == "problem.unknown_setting");
    let pill_config = name
        .map(|name| pills::read_pill_config(&loaded_settings.folders, name))
        .filter(|pill_config| !pill_config.is_empty());
    let (Some(pill), Some(pill_config)) = (name.map(ToOwned::to_owned), pill_config) else {
        return problem.clone();
    };
    let pill_value = loaded_settings.config.user_settings().get(&pill);
    let single_entry = pill_value.and_then(Json::as_object).filter(|settings| !settings.is_empty());
    let several_entries = pill_value.and_then(Json::as_array).filter(|items| {
        !items.is_empty()
            && items.iter().all(|item| item.as_object().is_some_and(|settings| !settings.is_empty()))
    });
    let entry_count = rows::all_entries(loaded_settings.config.all_settings())
        .iter()
        .filter(|(name, _)| *name == pill)
        .count();
    let mut fixes = Vec::new();
    if pill_config.contains_key("idSetting") && single_entry.is_some() | several_entries.is_some()
        || entry_count == 0 && single_entry.is_some()
    {
        fixes.push(Fix::MoveToRow {
            pill: pill.clone(),
            row: rows::default_row_path(loaded_settings.config.all_settings()),
        });
    } else if entry_count == 1 && single_entry.is_some() && !edit::has_comments(src, &pill) {
        fixes.push(Fix::MergeIntoEntry { pill: pill.clone() });
    }
    // It may be something else, such as a box with pills in it. The user has to deal with that.
    if single_entry.is_some() || several_entries.is_some() {
        fixes.push(Fix::RemovePill { pill: pill.clone() });
    }
    let values = vec![("pill", TextValue::from(pill))];
    Problem { key: "problem.pill_beside_the_bar", values, fixes, ..problem.clone() }
}

/// Returns an unused value for the setting that tells a pill's entries apart. It is the first free number,
/// from 1.
pub fn unused_id(config: &Object, pill: &str, key: &str) -> String {
    let entries = rows::all_entries(config);
    let used_ids: Vec<_> = entries
        .iter()
        .filter(|(name, _)| name == pill)
        .filter_map(|(_, entry_settings)| entry_settings.get(key))
        .collect();
    (1_usize..)
        .map(|n| n.to_string())
        .find(|id| !used_ids.iter().any(|used_id| *used_id == id))
        .unwrap_or_default()
}

/// Gives a value to the setting `key` in each entry of a pill that has only its name. The value must not be
/// used already in `config`.
pub fn with_ids(rows: &Json, config: &Object, pill: &str, key: &str) -> Json {
    match rows {
        Json::Array(items) => items
            .iter()
            .map(|item| {
                if item == pill {
                    json!({ pill: { key: unused_id(config, pill, key) } })
                } else {
                    with_ids(item, config, pill, key)
                }
            })
            .collect(),
        Json::Object(members) => {
            members.iter().map(|(name, value)| (name.clone(), with_ids(value, config, pill, key))).collect()
        }
        _ => rows.clone(),
    }
}

/// Finds the name that was probably meant. At most two letters may differ, or one if the name is shorter than
/// five.
fn nearest_name<'a>(key: &str, known_names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let max_letters_apart = if key.chars().count() < 5 { 1 } else { 2 };
    let with_distance = known_names
        .map(|known_name| (edit_distance(&key.to_lowercase(), &known_name.to_lowercase()), known_name));
    with_distance
        .filter(|(distance, _)| *distance <= max_letters_apart)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, known_name)| known_name)
}

/// Counts how many letters have to be added, removed or changed to get from one text to the other.
fn edit_distance(first_name: &str, second_name: &str) -> usize {
    let second_characters: Vec<_> = second_name.chars().collect();
    let mut row: Vec<_> = (0..=second_characters.len()).collect();
    for (i, a) in first_name.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in second_characters.iter().enumerate() {
            let with_change = diagonal + usize::from(a != *b);
            diagonal = row[j + 1];
            row[j + 1] = with_change.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[second_characters.len()]
}
