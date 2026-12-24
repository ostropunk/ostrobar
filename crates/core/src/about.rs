//! A pill's settings, as they are shown to the user. They come from the pill's `<Name>Config.json`. The help
//! for each setting is the comment beside it there, or the text in the pill's language files.

use crate::{
    Object,
    catalogue::{self, Kind},
    config, edit,
    folders::{self, Folders},
    layout::{self, own_settings},
    pills::Found,
    providers, rows,
};
use serde::Serialize;
use serde_json::Value as Json;
use std::path::Path;

/// A pill that is on the bar, or that only runs as a service. A pill with several entries has one of these
/// for each different set of settings.
#[derive(Debug, Clone)]
pub struct OnBar {
    pub pill: String,
    pub instance: String,
    /// What the user has written in the pill's entry.
    pub own: Object,
    /// Whether the pill has something to open, such as a card.
    pub opens: bool,
    /// Whether the pill is on a bar at the left or right edge.
    pub on_side: bool,
    /// Whether the pill is told the bar's geographic location.
    pub told: bool,
    /// Whether the pill isn't on any bar, and only runs as a service.
    pub only_service: bool,
}

/// Everything that the pill's page in the settings shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub pill: String,
    pub instance: String,
    pub title: String,
    pub opens: bool,
    /// "card" or "panel", if the user has chosen one.
    pub opens_as: Option<String>,
    /// Whether the pill shows its text on a side bar. It is `None` if the pill isn't on one.
    pub side_text: Option<bool>,
    pub settings: Vec<Setting>,
    pub extras: Vec<Extra>,
    /// Whether the pill is told the bar's geographic location.
    pub told: bool,
    /// What the pill stores about the user, in the user's language. It comes from `"keeps"`, and is empty if
    /// the pill stores nothing.
    pub keeps: String,
    /// What the pill provides without being on the bar. It is empty if it provides nothing.
    pub gives: String,
    /// Whether the pill is listed in `"services"`, so that it runs even when it isn't on the bar.
    pub kept: bool,
    pub on_the_bar: bool,
    /// The setting that tells the entries apart, if the pill can be on the bar several times. It comes from
    /// `"several"`.
    pub several: Option<String>,
    /// The rows that the pill is in, each written as the path to it in the config, such as "bar/right".
    pub places: Vec<String>,
}

/// A pill that is neither on the bar nor a service. It may or may not be installed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Other {
    pub pill: String,
    pub title: String,
    pub about: String,
    /// What the pill provides without being on the bar. It is empty if it provides nothing.
    pub gives: String,
    pub needs: Vec<String>,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Setting {
    pub key: String,
    pub name: String,
    pub note: String,
    /// "boolean", "number", "text", "list" or "object", from `config::kind`.
    pub kind: &'static str,
    pub value: Json,
    pub default: Json,
    /// Whether the user has set the value.
    pub own: bool,
    /// The possible values, if the pill's config file lists them.
    pub options: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub value: String,
    pub name: String,
    pub note: String,
}

/// Something the pill gives to other pills if the user has turned it on. It comes from `"extras"`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extra {
    pub id: String,
    pub says: String,
    pub on: bool,
}

/// The settings that every pill has: how it opens, and whether it shows its text on a side bar.
const OF_THE_BAR: [&str; 2] = ["opensAs", "sideText"];

pub fn about(folders: &Folders, language: &str, config: &Object, on_bar: &OnBar) -> Option<About> {
    let found = Found::new(folders, &on_bar.pill).ok()?;
    // The pill is listed in "services" but provides no service, so it doesn't run.
    if on_bar.only_service && found.service().is_none() {
        return None;
    }
    let words = Words::read(&found, language);
    let defaults = settings(&found);
    let notes = notes(&found, &on_bar.pill);
    let filled: Object = defaults.clone().into_iter().chain(own_settings(&on_bar.own)).collect();
    // The user's own providers are among the choices.
    let chooses = providers::setting(&found.about);
    let own = |listed: &[(String, String)]| {
        let note = chooses.and_then(|key| words.setting(key, "own.note")).unwrap_or_default();
        let own = providers::all(folders, &on_bar.pill).into_iter();
        // A name that is already listed is the pill's own.
        let own = own.filter(|one| !listed.iter().any(|(value, _)| *value == one.id));
        own.map(|one| Choice { value: one.id, name: one.name, note: note.clone() }).collect()
    };
    let one = |(key, default): (&String, &Json)| {
        let (note, listed) = notes
            .iter()
            .find(|(k, ..)| k == key)
            .map(|(_, n, l)| (n.as_str(), l.as_slice()))
            .unwrap_or_default();
        let said = words.setting(key, "note");
        let option = |(value, what): &(String, String)| {
            let at = if value.is_empty() {
                "empty".into()
            } else {
                value.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_")
            };
            Choice {
                value: value.clone(),
                name: words.setting(key, &format!("option.{at}")).unwrap_or_else(|| value.clone()),
                note: words
                    .setting(key, &format!("option.{at}.note"))
                    .unwrap_or_else(|| if said.is_none() { what.clone() } else { String::new() }),
            }
        };
        Setting {
            key: key.clone(),
            name: words.setting(key, "").unwrap_or_else(|| key.clone()),
            note: said.clone().unwrap_or_else(|| note.to_owned()),
            kind: config::kind(default),
            value: filled.get(key).unwrap_or(default).clone(),
            default: default.clone(),
            own: on_bar.own.contains_key(key),
            options: listed
                .iter()
                .map(option)
                .chain(if chooses == Some(key) { own(listed) } else { Vec::new() })
                .collect(),
        }
    };
    let shown = defaults
        .iter()
        .filter(|(key, _)| applies(&found, key, &filled) && !secret(&found).contains(key))
        .map(one)
        .collect();
    let on = |id: &str| config.get("extras").and_then(|e| e.get(id)) == Some(&Json::Bool(true));
    let extras = found.about.get("extras").and_then(Json::as_object).into_iter().flatten();
    let extras = extras.map(|(id, says)| Extra {
        id: id.clone(),
        says: words
            .of(&format!("config.extra.{id}"))
            .unwrap_or_else(|| says.as_str().unwrap_or_default().into()),
        on: on(id),
    });
    let keeps = found.about.get("keeps").and_then(Json::as_str).unwrap_or_default();
    Some(About {
        pill: on_bar.pill.clone(),
        instance: on_bar.instance.clone(),
        opens: on_bar.opens,
        opens_as: on_bar.own.get("opensAs").and_then(Json::as_str).map(Into::into),
        side_text: on_bar.on_side.then(|| found.side_text(&on_bar.own)),
        title: words.of("pill_name").unwrap_or_else(|| on_bar.pill.clone()),
        settings: shown,
        extras: extras.collect(),
        told: on_bar.told,
        keeps: words.of(keeps).unwrap_or_else(|| keeps.into()),
        gives: words.gives(&found),
        kept: layout::services(config).iter().any(|kept| kept.name == on_bar.pill),
        on_the_bar: !on_bar.only_service,
        several: found.about.get("several").and_then(Json::as_str).map(Into::into),
        places: rows::places(config, &on_bar.pill, &own_settings(&on_bar.own)),
    })
}

/// Returns the pills that the user can add, without those that are already there.
pub fn others(folders: &Folders, language: &str, on_bar: &[OnBar]) -> Vec<Other> {
    let is_wanted = |name: &str| !on_bar.iter().any(|p| p.pill == name);
    let one = |kind: Kind| Other {
        pill: kind.name,
        title: kind.title,
        about: kind.about,
        gives: kind.gives.unwrap_or_default(),
        needs: kind.needs,
        installed: kind.package.is_none(),
    };
    let mut all: Vec<_> = catalogue::some(folders, language, is_wanted).into_iter().map(one).collect();
    all.sort_by_key(|one| one.title.to_lowercase());
    all
}

/// Works out what to change in a pill's entry when one setting changes. The result has that setting, and
/// removes the settings that no longer apply because of it. A `value` of `None`, or one equal to the default,
/// brings back the default.
pub fn change(folders: &Folders, on_bar: &OnBar, key: &str, value: Option<&Json>) -> Result<Object, String> {
    let found = Found::new(folders, &on_bar.pill).map_err(|_| format!("no pill \"{}\"", on_bar.pill))?;
    let defaults = settings(&found);
    let right = match (key, value) {
        (_, None) => true,
        ("opensAs", Some(v)) => v == "card" || v == "panel",
        ("sideText", Some(v)) => v.is_boolean(),
        (key, Some(v)) => defaults.get(key).is_some_and(|d| config::kind(d) == config::kind(v)),
    };
    if !right || !defaults.contains_key(key) && !OF_THE_BAR.contains(&key) {
        return Err(format!("\"{}\" has no \"{key}\" like that", on_bar.pill));
    }
    let default = match key {
        "sideText" => Some(Json::Bool(found.side_text(&Object::new()))),
        _ => defaults.get(key).cloned(),
    };
    let value = value.filter(|v| default.as_ref().map(edit::whole) != Some(edit::whole(v)));
    let mut filled: Object = defaults.into_iter().chain(own_settings(&on_bar.own)).collect();
    if let Some(now) = value.cloned().or(default) {
        filled.insert(key.into(), now);
    }
    let mut changes: Object = [(key.to_owned(), value.cloned().unwrap_or_default())].into_iter().collect();
    for other in on_bar.own.keys().filter(|other| *other != key && !applies(&found, other, &filled)) {
        changes.insert(other.clone(), Json::Null);
    }
    Ok(changes)
}

fn settings(found: &Found) -> Object {
    found.about.get("settings").and_then(Json::as_object).cloned().unwrap_or_default()
}

/// Returns the settings that are set in the pill's own card and saved in the keyring, such as `"secrets":
/// ["contact"]`.
pub fn secrets(folders: &Folders, pill: &str) -> Vec<String> {
    Found::new(folders, pill).map(|found| secret(&found)).unwrap_or_default()
}

fn secret(found: &Found) -> Vec<String> {
    let all = found.about.get("secrets").and_then(Json::as_array);
    all.into_iter().flatten().filter_map(Json::as_str).map(String::from).collect()
}

/// Whether a setting applies now. With `"shownWhen": { "model": { "provider": "openmeteo" } }`, the setting
/// `model` only has a meaning when `provider` is `openmeteo`.
fn applies(found: &Found, key: &str, filled: &Object) -> bool {
    let when = found.about.get("shownWhen").and_then(|w| w.get(key)).and_then(Json::as_object);
    when.into_iter().flatten().all(|(other, wanted)| {
        let now = filled.get(other).unwrap_or(&Json::Null);
        wanted.as_array().map_or_else(|| wanted == now, |any| any.contains(now))
    })
}

/// A setting's key, its help and its possible values. The help is the comment above the setting in the file
/// and the comment after it. If two or more of the lines list a value, such as `// "smhi"   SMHI (Sweden)`,
/// those lines are the possible values instead.
type Note = (String, String, Vec<(String, String)>);

fn notes(found: &Found, pill: &str) -> Vec<Note> {
    let text = folders::read(&found.config_path(pill)).ok().flatten().unwrap_or_default();
    let listed = |line: &String| {
        let (value, what) = line.strip_prefix('"')?.split_once('"')?;
        what.starts_with("  ").then(|| (value.to_owned(), what.trim().to_owned()))
    };
    let one = |(key, lines): (String, Vec<String>)| {
        let values: Vec<_> = lines.iter().filter_map(listed).collect();
        let many = values.len() >= 2;
        let note: Vec<_> =
            lines.iter().filter(|l| !many || listed(l).is_none()).map(String::as_str).collect();
        (key, note.join(" "), if many { values } else { Vec::new() })
    };
    edit::comments(&text, "settings").into_iter().map(one).collect()
}

/// A pill's texts in the user's language, and in English for those that are missing.
pub(crate) struct Words {
    here: Object,
    english: Object,
}

impl Words {
    fn read(found: &Found, code: &str) -> Self {
        Self::in_folder(&found.folder, code)
    }

    pub(crate) fn in_folder(folder: &Path, code: &str) -> Self {
        let file = |code: &str| {
            let text = folders::read(&folder.join("languages").join(format!("{code}.json"))).ok().flatten();
            let file = text.and_then(|t| config::object(&t).ok());
            file.and_then(|f| f.get("text")?.as_object().cloned()).unwrap_or_default()
        };
        let code = if crate::language::is_code(code) { code } else { "en" };
        Self { here: file(code), english: file("en") }
    }

    pub(crate) fn of(&self, key: &str) -> Option<String> {
        let said = |words: &Object| words.get(key)?.as_str().filter(|s| !s.is_empty()).map(ToOwned::to_owned);
        said(&self.here).or_else(|| said(&self.english))
    }

    fn gives(&self, found: &Found) -> String {
        let Some(gives) = found.service() else { return String::new() };
        self.of("config.gives").unwrap_or_else(|| gives.into())
    }

    fn setting(&self, key: &str, part: &str) -> Option<String> {
        self.of(&if part.is_empty() { format!("setting.{key}") } else { format!("setting.{key}.{part}") })
    }
}
