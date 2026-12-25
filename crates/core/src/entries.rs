//! Finds what is wrong inside the settings in the user's config, mostly in the pills' entries, and how to
//! correct it. The bar makes the correction when the user agrees to it.

use crate::{
    Object, captures, config, edit, folders, json_text,
    loaded_settings::LoadedSettings,
    pills,
    problem::{Problem, TextValue},
    rows::{self, PillNames},
};
use serde_json::{Value as Json, json};

/// The settings that any pill's entry can have. They belong to the box or to the bar, not to the pill.
const COMMON_SETTINGS: [&str; 8] =
    ["hiddenByCards", "anchor", "cardsOpenTowards", "hideFirst", "opensAs", "sideText", "dateTime", "units"];

/// The settings that are objects where every name is in the default config.
const OBJECTS_WITH_DEFAULTS: [&str; 4] = ["fonts", "cardTimes", "lens", "prompter"];

const MODE_SETTINGS: [&str; 8] =
    ["when", "bar", "aboveFullscreen", "startCommand", "onStart", "onEnd", "notifications", "giveWay"];

const MODE_NOTIFICATION_SETTINGS: [&str; 4] = ["popups", "bell", "popupGroups", "critical"];

const AUTOMATION_SETTINGS: [&str; 18] = [
    "from",
    "to",
    "repeat",
    "weather",
    "forecast",
    "within",
    "temperature",
    "event",
    "app",
    "variant",
    "theme",
    "doNotDisturb",
    "nightLight",
    "wallpaper",
    "mode",
    "set",
    "launch",
    "close",
];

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
    problems.extend(unknown_inner_settings(loaded_settings).into_iter().map(|(setting, line_path)| {
        Problem {
            key: "problem.unknown_setting",
            values: vec![("setting", setting.into())],
            file: path.into(),
            line: json_text::line_of_path(&src, &line_path.iter().map(String::as_str).collect::<Vec<_>>()),
            fixes: Vec::new(),
        }
    }));
    problems.extend(wrong_kinds_in_prompter(loaded_settings, &src));
    problems.extend(capture_mistakes(loaded_settings, &src));
    problems.extend(unknown_capture_choices(loaded_settings, &src));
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
        for entry_settings in &pill_entries {
            for setting in unknown_names_in_settings(&pill_config, entry_settings) {
                let values = vec![("setting", setting.as_str().into())];
                add_problem("problem.entry_unknown", entry_settings, values, Vec::new());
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

/// Finds the prompter's settings that have another kind of value than the default, such as a text instead of a number.
fn wrong_kinds_in_prompter(loaded_settings: &LoadedSettings, src: &str) -> Vec<Problem> {
    let config = &loaded_settings.config;
    let mut problems = Vec::new();
    for path in [&["prompter"][..], &["prompter", "keys"]] {
        let find = |value: Option<&Json>| {
            path[1..].iter().try_fold(value?.clone(), |value, name| value.get(name).cloned())
        };
        let (users, defaults) =
            (find(config.user_settings().get(path[0])), find(config.default_value(path[0])));
        for (name, value) in users.iter().filter_map(Json::as_object).flatten() {
            let Some(default_value) = defaults.as_ref().and_then(|defaults| defaults.get(name)) else {
                continue;
            };
            let (wanted_kind, kind) = (config::value_kind(default_value), config::value_kind(value));
            if wanted_kind == kind {
                continue;
            }
            let kind_name = |kind| TextValue::from_key(&format!("kind.{kind}"));
            let setting_path: Vec<_> = path.iter().copied().chain([name.as_str()]).collect();
            problems.push(Problem {
                key: "problem.wrong_kind",
                values: vec![
                    ("setting", setting_path.join(".").into()),
                    ("want", kind_name(wanted_kind)),
                    ("got", kind_name(kind)),
                ],
                file: config.user_path().into(),
                line: json_text::line_of_path(src, &setting_path),
                fixes: Vec::new(),
            });
        }
    }
    problems
}

/// Finds what is written in the wrong way in "captures".
fn capture_mistakes(loaded_settings: &LoadedSettings, src: &str) -> Vec<Problem> {
    let captures = loaded_settings.config.user_settings().get("captures");
    let describe_problem = |setting_path: Vec<&str>| Problem {
        key: "problem.wrong_captures",
        values: vec![("setting", setting_path.join(".").into())],
        file: loaded_settings.config.user_path().into(),
        line: json_text::line_of_path(src, &setting_path),
        fixes: Vec::new(),
    };
    captures.map(captures::mistakes).unwrap_or_default().into_iter().map(describe_problem).collect()
}

/// Finds the words in "captures" that aren't among its choices.
fn unknown_capture_choices(loaded_settings: &LoadedSettings, src: &str) -> Vec<Problem> {
    let unknown_choices = captures::unknown_choices(loaded_settings.config.user_settings()).into_iter();
    let describe_problem = |(setting_path, value, choices): (Vec<String>, String, String)| Problem {
        key: "problem.unknown_capture_choice",
        values: vec![
            ("setting", setting_path.join(".").into()),
            ("value", value.into()),
            ("choices", choices.into()),
        ],
        file: loaded_settings.config.user_path().into(),
        line: json_text::line_of_path(src, &setting_path.iter().map(String::as_str).collect::<Vec<_>>()),
        fixes: Vec::new(),
    };
    unknown_choices.map(describe_problem).collect()
}

/// Finds the names inside a pill's own settings that the pill doesn't read, such as a misspelled one in "colors". The
/// pill lists the names that it reads under "innerNames" in its config: `{ "groups": ["name", "where"], "groups.where":
/// ["x", "y"] }`. A setting that isn't listed there can have any names. Each unknown name is returned once, with the path
/// to it.
fn unknown_names_in_settings(pill_config: &Object, entry_settings: &Object) -> Vec<String> {
    let mut unknown_names = Vec::new();
    for (path, known_names) in pill_config.get("innerNames").and_then(Json::as_object).into_iter().flatten() {
        let Some(known_names) = known_names.as_array() else { continue };
        for object in objects_at(entry_settings, path) {
            for name in object.keys().filter(|name| !known_names.iter().any(|known_name| known_name == *name))
            {
                let full_path = format!("{path}.{name}");
                if !unknown_names.contains(&full_path) {
                    unknown_names.push(full_path);
                }
            }
        }
    }
    unknown_names
}

/// Returns the objects at a path such as "groups.where". A list on the way stands for each of its items.
fn objects_at<'a>(settings: &'a Object, path: &str) -> Vec<&'a Object> {
    path.split('.').fold(vec![settings], |objects, key| {
        let values = objects.into_iter().filter_map(|object| object.get(key));
        let items =
            values.flat_map(|value| value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice));
        items.filter_map(Json::as_object).collect()
    })
}

/// Finds the names inside the bar's own settings that nothing reads, such as a misspelled one in "lens".
/// Returns each as it is shown to the user, with the keys that lead to its line, or to the list that it is
/// in.
fn unknown_inner_settings(loaded_settings: &LoadedSettings) -> Vec<(String, Vec<String>)> {
    let user_settings = loaded_settings.config.user_settings();
    let mut unknown_settings = Vec::new();
    let mut check = |path: &[&str], value: Option<&Json>, is_known: &dyn Fn(&str) -> bool| {
        let names = value.and_then(Json::as_object).into_iter().flat_map(Object::keys);
        for name in names.filter(|name| !is_known(name)) {
            let line_path = path.iter().copied().chain([name.as_str()]).map(Into::into).collect();
            unknown_settings.push((format!("{}.{name}", path.join(".")), line_path));
        }
    };
    for key in OBJECTS_WITH_DEFAULTS {
        let default_value = loaded_settings.config.default_value(key);
        check(&[key], user_settings.get(key), &|name| {
            default_value.is_none_or(|default_value| default_value.get(name).is_some())
        });
    }
    let default_keys =
        loaded_settings.config.default_value("prompter").and_then(|prompter| prompter.get("keys"));
    let user_keys = user_settings.get("prompter").and_then(|prompter| prompter.get("keys"));
    check(&["prompter", "keys"], user_keys, &|name| {
        default_keys.is_none_or(|default_keys| default_keys.get(name).is_some())
    });
    // A pill doesn't have to say in its config what it can share, and nothing is known about one that isn't
    // installed.
    check(&["extras"], user_settings.get("extras"), &|id| {
        let pill = id.split('.').next().unwrap_or_default();
        let pill_config = pills::read_pill_config(&loaded_settings.folders, pill);
        pill_config.get("extras").is_none_or(|extras| extras.get(id).is_some())
    });
    for (mode, settings) in user_settings.get("modes").and_then(Json::as_object).into_iter().flatten() {
        check(&["modes", mode], Some(settings), &|name| MODE_SETTINGS.contains(&name));
        check(&["modes", mode, "notifications"], settings.get("notifications"), &|name| {
            MODE_NOTIFICATION_SETTINGS.contains(&name)
        });
    }
    for automation in user_settings.get("automations").and_then(Json::as_array).into_iter().flatten() {
        for name in automation.as_object().into_iter().flat_map(Object::keys) {
            if !AUTOMATION_SETTINGS.contains(&name.as_str()) {
                unknown_settings.push((format!("automations.{name}"), vec!["automations".into()]));
            }
        }
    }
    unknown_settings.extend(rows::unknown_box_settings(user_settings).into_iter().map(|setting| {
        let row_path = setting.rsplit_once('/').map_or("", |(row_path, _)| row_path);
        let line_path = row_path.split('/').map(Into::into).collect();
        (setting, line_path)
    }));
    unknown_settings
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
