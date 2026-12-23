//! Finds what is wrong in the pills' entries in the user's config, and how to correct it. The bar makes the
//! correction when the user agrees to it.

use crate::{
    Object, edit, folders, pills,
    problem::{Problem, Say},
    rows::{self, Names},
    setup::Setup,
};
use serde_json::{Value as Json, json};

/// The settings that any pill's entry can have. They belong to the box or to the bar, not to the pill.
const ANYONES: [&str; 8] =
    ["yields", "anchor", "grow", "optional", "opensAs", "sideText", "dateTime", "units"];

/// What can be done about a problem.
#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    /// Corrects the name of a setting in one entry.
    Rename { pill: String, own: Object, from: String, to: String },
    /// Gives one entry a value for the setting that tells it apart from the others.
    Set { pill: String, own: Object, key: String, value: String },
    /// Moves a pill that is written beside the bar into this row.
    Place { pill: String, row: String },
    /// Moves the settings of a pill that is written beside the bar into the entry that it already has on the
    /// bar.
    Merge { pill: String },
    /// Removes a pill that is written beside the bar.
    Remove { pill: String },
    /// Opens the pill's page in the settings, where the user makes the correction.
    Settings { pill: String, instance: String },
}

impl Fix {
    /// Returns the text of the button, as a key in the language files and its values.
    pub fn says(&self) -> (&'static str, Vec<(&'static str, Say)>) {
        match self {
            Self::Rename { to, .. } => ("fix.rename", vec![("setting", to.as_str().into())]),
            Self::Set { key, value, .. } => {
                ("fix.set", vec![("setting", key.as_str().into()), ("value", value.as_str().into())])
            }
            Self::Place { .. } => ("fix.place", Vec::new()),
            Self::Merge { pill } => ("fix.merge", vec![("pill", pill.as_str().into())]),
            Self::Remove { .. } => ("fix.remove", Vec::new()),
            Self::Settings { .. } => ("fix.settings", Vec::new()),
        }
    }

    /// Returns the config's text with the correction made. `now` is the whole config with the defaults.
    /// Returns `None` if the entry no longer exists, or if the user has to make the correction.
    pub fn apply(&self, src: &str, defaults: &str, now: &Object) -> Option<String> {
        match self {
            Self::Rename { pill, own, from, to } => edit::rename(src, pill, own, from, to),
            Self::Set { pill, own, key, value } => {
                let changes = [(key.clone(), json!(value))].into_iter().collect();
                edit::pill(src, defaults, pill, Some(own), &changes)
            }
            Self::Place { pill, row } => {
                edit::into_row(src, defaults, now, &row.split('/').collect::<Vec<_>>(), pill)
            }
            Self::Merge { pill } => {
                let its = crate::config::object(src).ok()?.get(pill)?.as_object()?.clone();
                edit::pill(&edit::value(src, pill, None)?, defaults, pill, None, &its)
            }
            Self::Remove { pill } => edit::value(src, pill, None),
            Self::Settings { .. } => None,
        }
    }
}

/// Returns the problems found while reading the setup, followed by those in the entries.
pub fn problems(setup: &Setup) -> Vec<Problem> {
    let path = setup.config.path();
    let src = folders::read(path).ok().flatten().unwrap_or_default();
    let mut all: Vec<_> = setup.problems.iter().map(|problem| beside(setup, &src, problem)).collect();
    let entries = rows::entries(setup.config.own());
    let names: Names = entries.iter().map(|(pill, _)| pill.clone()).collect();
    for pill in names {
        // Nothing is known about a pill that doesn't exist, and that problem is already reported.
        let about = pills::about(&setup.folders, &pill);
        let known = about.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let its: Vec<_> = entries.iter().filter(|(name, _)| *name == pill).map(|(_, own)| own).collect();
        let mut say = |key, own: &Object, mut values: Vec<(&'static str, Say)>, fixes| {
            values.push(("pill", pill.as_str().into()));
            let line = edit::line_of_entry(&src, &pill, own);
            all.push(Problem { key, values, file: path.into(), line, fixes });
        };
        for own in &its {
            let is_unknown = |key: &&String| !known.contains_key(*key) && !ANYONES.contains(&key.as_str());
            for key in own.keys().filter(|_| !known.is_empty()).filter(is_unknown) {
                let to = nearest(key, known.keys().filter(|to| !own.contains_key(*to)));
                let fix = to.map(|to| Fix::Rename {
                    pill: pill.clone(),
                    own: (*own).clone(),
                    from: key.clone(),
                    to: to.clone(),
                });
                say(
                    "problem.entry_unknown",
                    own,
                    vec![("setting", key.as_str().into())],
                    fix.into_iter().collect(),
                );
            }
        }
        let Some(key) = about.get("several").and_then(Json::as_str) else { continue };
        let id = |own: &Object| own.get(key).and_then(Json::as_str).unwrap_or_default().trim().to_owned();
        let mut taken: Names = its.iter().map(|own| id(own)).collect();
        let mut seen = Names::new();
        for own in &its {
            let now = id(own);
            if !now.is_empty() && seen.insert(now.clone()) {
                continue;
            }
            let Some(value) = (1..).map(|n| n.to_string()).find(|value| !taken.contains(value)) else {
                break;
            };
            taken.insert(value.clone());
            let fix = Fix::Set { pill: pill.clone(), own: (*own).clone(), key: key.into(), value };
            let what = if now.is_empty() { "problem.entry_without" } else { "problem.entry_twice" };
            say(what, own, vec![("setting", key.into()), ("value", now.as_str().into())], vec![fix]);
        }
    }
    all
}

/// Changes the problem of an unknown setting if the setting is the name of a pill. Settings for a pill have
/// no effect beside the bar's rows, and it is more helpful to say that than that the bar has no such setting.
fn beside(setup: &Setup, src: &str, problem: &Problem) -> Problem {
    let name = problem.value("setting").filter(|_| problem.key == "problem.unknown_setting");
    let about = name.map(|name| pills::about(&setup.folders, name)).filter(|about| !about.is_empty());
    let (Some(pill), Some(about)) = (name.map(ToOwned::to_owned), about) else { return problem.clone() };
    let its = setup.config.own().get(&pill);
    let one = its.and_then(Json::as_object).filter(|own| !own.is_empty());
    let many = its.and_then(Json::as_array).filter(|all| {
        !all.is_empty() && all.iter().all(|one| one.as_object().is_some_and(|own| !own.is_empty()))
    });
    let there = rows::entries(setup.config.data()).iter().filter(|(name, _)| *name == pill).count();
    let mut fixes = Vec::new();
    if about.contains_key("several") && one.is_some() | many.is_some() || there == 0 && one.is_some() {
        fixes.push(Fix::Place { pill: pill.clone(), row: rows::usual(setup.config.data()) });
    } else if there == 1 && one.is_some() && !edit::has_comments(src, &pill) {
        fixes.push(Fix::Merge { pill: pill.clone() });
    }
    // It may be something else, such as a box with pills in it. The user has to deal with that.
    if one.is_some() || many.is_some() {
        fixes.push(Fix::Remove { pill: pill.clone() });
    }
    let values = vec![("pill", Say::from(pill))];
    Problem { key: "problem.pill_beside_the_bar", values, fixes, ..problem.clone() }
}

/// Returns an unused value for the setting that tells a pill's entries apart. It is the first free number,
/// from 1.
pub fn free(config: &Object, pill: &str, key: &str) -> String {
    let entries = rows::entries(config);
    let its: Vec<_> =
        entries.iter().filter(|(name, _)| name == pill).filter_map(|(_, own)| own.get(key)).collect();
    (1_usize..).map(|n| n.to_string()).find(|id| !its.iter().any(|one| *one == id)).unwrap_or_default()
}

/// Gives a value to the setting `key` in each entry of a pill that has only its name. The value must not be
/// used already in `config`.
pub fn told_apart(rows: &Json, config: &Object, pill: &str, key: &str) -> Json {
    match rows {
        Json::Array(all) => all
            .iter()
            .map(|one| {
                if one == pill {
                    json!({ pill: { key: free(config, pill, key) } })
                } else {
                    told_apart(one, config, pill, key)
                }
            })
            .collect(),
        Json::Object(all) => {
            all.iter().map(|(name, its)| (name.clone(), told_apart(its, config, pill, key))).collect()
        }
        _ => rows.clone(),
    }
}

/// Finds the name that was probably meant. At most two letters may differ, or one if the name is shorter than
/// five.
fn nearest<'a>(key: &str, all: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let most = if key.chars().count() < 5 { 1 } else { 2 };
    let near = all.map(|to| (letters_apart(&key.to_lowercase(), &to.to_lowercase()), to));
    near.filter(|(apart, _)| *apart <= most).min_by_key(|(apart, _)| *apart).map(|(_, to)| to)
}

/// Counts how many letters have to be added, removed or changed to get from one text to the other.
fn letters_apart(one: &str, other: &str) -> usize {
    let other: Vec<_> = other.chars().collect();
    let mut row: Vec<_> = (0..=other.len()).collect();
    for (i, a) in one.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, b) in other.iter().enumerate() {
            let change = corner + usize::from(a != *b);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[other.len()]
}
