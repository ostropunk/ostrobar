//! What's wrong in the pills' entries in the user's config, and how it can be put right: by the bar, once the user says so.

use crate::{
    Object, edit, folders, pills,
    problem::{Problem, Say},
    rows::{self, Names},
    setup::Setup,
};
use serde_json::{Value as Json, json};

/// A box's own, and the bar's, in any pill's entry.
const ANYONES: [&str; 8] =
    ["yields", "anchor", "grow", "optional", "opensAs", "sideText", "dateTime", "units"];

/// What can be done about a problem.
#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    /// One entry's setting by its right name.
    Rename { pill: String, own: Object, from: String, to: String },
    /// One entry's setting that tells it apart.
    Set { pill: String, own: Object, key: String, value: String },
    /// A pill that's written beside the bar, into this row.
    Place { pill: String, row: String },
    /// The same when it's on the bar already: its entry there gets the settings.
    Merge { pill: String },
    /// Or away.
    Remove { pill: String },
    /// The user does it, on the pill's page in the settings.
    Settings { pill: String, instance: String },
}

impl Fix {
    /// What its button says.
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

    /// The config's text with it done. `now`: the whole config as it holds. None: it isn't there any more, or isn't for the bar to do.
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

/// The setup's problems, with those of the entries.
pub fn problems(setup: &Setup) -> Vec<Problem> {
    let path = setup.config.path();
    let src = folders::read(path).ok().flatten().unwrap_or_default();
    let mut all: Vec<_> = setup.problems.iter().map(|problem| beside(setup, &src, problem)).collect();
    let entries = rows::entries(setup.config.own());
    let names: Names = entries.iter().map(|(pill, _)| pill.clone()).collect();
    for pill in names {
        // (nothing's known of one that isn't there: that's said already)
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

/// A pill's settings beside the bar's rows do nothing: that's said, not that the bar has no such setting.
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
    // (what else it may be, such as a box with pills in it, is for the user to see to)
    if one.is_some() || many.is_some() {
        fixes.push(Fix::Remove { pill: pill.clone() });
    }
    let values = vec![("pill", Say::from(pill))];
    Problem { key: "problem.pill_beside_the_bar", values, fixes, ..problem.clone() }
}

/// What tells a new entry of a pill there may be many of from those there are.
pub fn free(config: &Object, pill: &str, key: &str) -> String {
    let entries = rows::entries(config);
    let its: Vec<_> =
        entries.iter().filter(|(name, _)| name == pill).filter_map(|(_, own)| own.get(key)).collect();
    (1_usize..).map(|n| n.to_string()).find(|id| !its.iter().any(|one| *one == id)).unwrap_or_default()
}

/// Rows where one that's there by its name alone has something to tell it apart. `config`: where it can't be the same as another.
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

/// The name that was meant: at most two letters are others, one for a short one.
fn nearest<'a>(key: &str, all: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let most = if key.chars().count() < 5 { 1 } else { 2 };
    let near = all.map(|to| (letters_apart(&key.to_lowercase(), &to.to_lowercase()), to));
    near.filter(|(apart, _)| *apart <= most).min_by_key(|(apart, _)| *apart).map(|(_, to)| to)
}

/// How many letters have to be put in, taken out or changed.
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
