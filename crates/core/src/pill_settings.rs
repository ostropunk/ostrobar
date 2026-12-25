//! A pill's settings, as they are shown to the user. They come from the pill's `<Name>Config.json`. The help
//! for each setting is the comment beside it there, or the text in the pill's language files.

use crate::{
    Object,
    catalogue::{self, AvailablePill},
    config, edit,
    folders::{self, Folders},
    layout::{self, settings_of_pill},
    pills::InstalledPill,
    providers, rows,
};
use serde::Serialize;
use serde_json::Value as Json;
use std::path::Path;

/// A pill that is on the bar, or that only runs as a service. A pill with several entries has one of these
/// for each different set of settings.
#[derive(Debug, Clone)]
pub struct ActiveEntry {
    pub pill: String,
    pub instance: String,
    /// What the user has written in the pill's entry.
    pub entry_settings: Object,
    /// Whether the pill has something to open, such as a card.
    pub can_open: bool,
    /// Whether the pill is on a bar at the left or right edge.
    pub is_on_side_bar: bool,
    /// Whether the pill is told the bar's geographic location.
    pub gets_location: bool,
    /// Whether the pill isn't on any bar, and only runs as a service.
    pub is_only_service: bool,
}

/// Everything that the pill's page in the settings shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PillPage {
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
    pub knows_location: bool,
    /// What the pill stores about the user, in the user's language. It comes from `"storedData"`, and is
    /// empty if the pill stores nothing.
    pub stored_data: String,
    /// What the pill provides without being on the bar. It is empty if it provides nothing.
    pub service_text: String,
    /// Whether the pill is listed in `"services"`, so that it runs even when it isn't on the bar.
    pub runs_in_background: bool,
    pub on_the_bar: bool,
    /// The setting that tells the entries apart, if the pill can be on the bar several times. It comes from
    /// `"idSetting"`.
    pub id_setting: Option<String>,
    /// The rows that the pill is in, each written as the path to it in the config, such as "bar/right".
    pub rows: Vec<String>,
}

/// A pill that is neither on the bar nor a service. It may or may not be installed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InactivePill {
    pub pill: String,
    pub title: String,
    pub description: String,
    /// What the pill provides without being on the bar. It is empty if it provides nothing.
    pub service_text: String,
    pub needs: Vec<String>,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub key: String,
    pub name: String,
    pub note: String,
    /// "boolean", "number", "text", "list" or "object", from `config::value_kind`.
    pub kind: &'static str,
    pub value: Json,
    pub default: Json,
    /// Whether the user has set the value.
    pub is_set_by_user: bool,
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
    pub description: String,
    pub on: bool,
}

/// The settings that every pill has: how it opens, and whether it shows its text on a side bar.
const BAR_SETTINGS: [&str; 2] = ["opensAs", "sideText"];

pub fn pill_page(
    folders: &Folders,
    language: &str,
    config: &Object,
    active_pill: &ActiveEntry,
) -> Option<PillPage> {
    let pill_info = InstalledPill::new(folders, &active_pill.pill).ok()?;
    // The pill is listed in "services" but provides no service, so it doesn't run.
    if active_pill.is_only_service && pill_info.service_description().is_none() {
        return None;
    }
    let texts = PillTexts::read(&pill_info, language);
    let defaults = default_settings(&pill_info);
    let setting_helps = setting_helps(&pill_info, &active_pill.pill);
    let current_settings: Object =
        defaults.clone().into_iter().chain(settings_of_pill(&active_pill.entry_settings)).collect();
    // The user's own providers are among the choices.
    let provider_setting = providers::provider_setting(&pill_info.config);
    let user_providers = |listed_options: &[(String, String)]| {
        let note = provider_setting.and_then(|key| texts.setting_text(key, "own.note")).unwrap_or_default();
        let providers = providers::list_providers(folders, &active_pill.pill).into_iter();
        // A name that is already listed is the pill's own.
        let new_providers =
            providers.filter(|provider| !listed_options.iter().any(|(value, _)| *value == provider.id));
        new_providers
            .map(|provider| Choice { value: provider.id, name: provider.name, note: note.clone() })
            .collect()
    };
    let describe_setting = |(key, default): (&String, &Json)| {
        let (note, listed) = setting_helps
            .iter()
            .find(|(k, ..)| k == key)
            .map(|(_, n, l)| (n.as_str(), l.as_slice()))
            .unwrap_or_default();
        let translated_help = texts.setting_text(key, "note");
        let describe_choice = |(value, description): &(String, String)| {
            let option_key = if value.is_empty() {
                "empty".into()
            } else {
                value.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_")
            };
            Choice {
                value: value.clone(),
                name: texts
                    .setting_text(key, &format!("option.{option_key}"))
                    .unwrap_or_else(|| value.clone()),
                note: texts.setting_text(key, &format!("option.{option_key}.note")).unwrap_or_else(|| {
                    if translated_help.is_none() { description.clone() } else { String::new() }
                }),
            }
        };
        Setting {
            key: key.clone(),
            name: texts.setting_text(key, "").unwrap_or_else(|| key.clone()),
            note: translated_help.clone().unwrap_or_else(|| note.to_owned()),
            kind: config::value_kind(default),
            value: current_settings.get(key).unwrap_or(default).clone(),
            default: default.clone(),
            is_set_by_user: active_pill.entry_settings.contains_key(key),
            options: listed
                .iter()
                .map(describe_choice)
                .chain(if provider_setting == Some(key) { user_providers(listed) } else { Vec::new() })
                .collect(),
        }
    };
    let settings = defaults
        .iter()
        .filter(|(key, _)| {
            is_applicable(&pill_info, key, &current_settings) && !listed_secrets(&pill_info).contains(key)
        })
        .map(describe_setting)
        .collect();
    let is_enabled = |id: &str| config.get("extras").and_then(|e| e.get(id)) == Some(&Json::Bool(true));
    let extras = pill_info.config.get("extras").and_then(Json::as_object).into_iter().flatten();
    let extras = extras.map(|(id, description)| Extra {
        id: id.clone(),
        description: texts
            .text(&format!("config.extra.{id}"))
            .unwrap_or_else(|| description.as_str().unwrap_or_default().into()),
        on: is_enabled(id),
    });
    let stored_data = pill_info.config.get("storedData").and_then(Json::as_str).unwrap_or_default();
    Some(PillPage {
        pill: active_pill.pill.clone(),
        instance: active_pill.instance.clone(),
        opens: active_pill.can_open,
        opens_as: active_pill.entry_settings.get("opensAs").and_then(Json::as_str).map(Into::into),
        side_text: active_pill
            .is_on_side_bar
            .then(|| pill_info.shows_text_on_side(&active_pill.entry_settings)),
        title: texts.text("pill_name").unwrap_or_else(|| active_pill.pill.clone()),
        settings,
        extras: extras.collect(),
        knows_location: active_pill.gets_location,
        stored_data: texts.text(stored_data).unwrap_or_else(|| stored_data.into()),
        service_text: texts.service_text(&pill_info),
        runs_in_background: layout::service_pills(config)
            .iter()
            .any(|service| service.name == active_pill.pill),
        on_the_bar: !active_pill.is_only_service,
        id_setting: pill_info.config.get("idSetting").and_then(Json::as_str).map(Into::into),
        rows: rows::rows_with_entry(
            config,
            &active_pill.pill,
            &settings_of_pill(&active_pill.entry_settings),
        ),
    })
}

/// Returns the pills that the user can add, without those that are already there.
pub fn inactive_pills(folders: &Folders, language: &str, active_pills: &[ActiveEntry]) -> Vec<InactivePill> {
    let is_wanted = |name: &str| !active_pills.iter().any(|p| p.pill == name);
    let describe_pill = |pill: AvailablePill| InactivePill {
        pill: pill.name,
        title: pill.title,
        description: pill.description,
        service_text: pill.service_text.unwrap_or_default(),
        needs: pill.needed_packages,
        installed: pill.package.is_none(),
    };
    let mut pills: Vec<_> =
        catalogue::matching_pills(folders, language, is_wanted).into_iter().map(describe_pill).collect();
    pills.sort_by_key(|pill| pill.title.to_lowercase());
    pills
}

/// Works out what to change in a pill's entry when one setting changes. The result has that setting, and
/// removes the settings that no longer apply because of it. A `value` of `None`, or one equal to the default,
/// brings back the default.
pub fn setting_changes(
    folders: &Folders,
    active_pill: &ActiveEntry,
    key: &str,
    value: Option<&Json>,
) -> Result<Object, String> {
    let pill_info = InstalledPill::new(folders, &active_pill.pill)
        .map_err(|_| format!("no pill \"{}\"", active_pill.pill))?;
    let defaults = default_settings(&pill_info);
    let is_valid = match (key, value) {
        (_, None) => true,
        ("opensAs", Some(v)) => v == "card" || v == "panel",
        ("sideText", Some(v)) => v.is_boolean(),
        (key, Some(v)) => defaults.get(key).is_some_and(|d| config::value_kind(d) == config::value_kind(v)),
    };
    if !is_valid || !defaults.contains_key(key) && !BAR_SETTINGS.contains(&key) {
        return Err(format!("\"{}\" has no \"{key}\" like that", active_pill.pill));
    }
    let default = match key {
        "sideText" => Some(Json::Bool(pill_info.shows_text_on_side(&Object::new()))),
        _ => defaults.get(key).cloned(),
    };
    let value =
        value.filter(|v| default.as_ref().map(edit::with_whole_numbers) != Some(edit::with_whole_numbers(v)));
    let mut new_settings: Object =
        defaults.into_iter().chain(settings_of_pill(&active_pill.entry_settings)).collect();
    if let Some(new_value) = value.cloned().or(default) {
        new_settings.insert(key.into(), new_value);
    }
    let mut changes: Object = [(key.to_owned(), value.cloned().unwrap_or_default())].into_iter().collect();
    for other in active_pill
        .entry_settings
        .keys()
        .filter(|other| *other != key && !is_applicable(&pill_info, other, &new_settings))
    {
        changes.insert(other.clone(), Json::Null);
    }
    Ok(changes)
}

fn default_settings(pill_info: &InstalledPill) -> Object {
    pill_info.config.get("settings").and_then(Json::as_object).cloned().unwrap_or_default()
}

/// Returns the settings that are set in the pill's own card and saved in the keyring, such as `"secrets":
/// ["contact"]`.
pub fn secret_settings(folders: &Folders, pill: &str) -> Vec<String> {
    InstalledPill::new(folders, pill).map(|pill_info| listed_secrets(&pill_info)).unwrap_or_default()
}

fn listed_secrets(pill_info: &InstalledPill) -> Vec<String> {
    let names = pill_info.config.get("secrets").and_then(Json::as_array);
    names.into_iter().flatten().filter_map(Json::as_str).map(String::from).collect()
}

/// Whether a setting applies now. With `"shownWhen": { "model": { "provider": "openmeteo" } }`, the setting
/// `model` only has a meaning when `provider` is `openmeteo`.
fn is_applicable(pill_info: &InstalledPill, key: &str, settings: &Object) -> bool {
    let conditions = pill_info.config.get("shownWhen").and_then(|w| w.get(key)).and_then(Json::as_object);
    conditions.into_iter().flatten().all(|(other, required_value)| {
        let current_value = settings.get(other).unwrap_or(&Json::Null);
        required_value.as_array().map_or_else(
            || required_value == current_value,
            |allowed_values| allowed_values.contains(current_value),
        )
    })
}

/// A setting's key, its help and its possible values. The help is the comment above the setting in the file
/// and the comment after it. If two or more of the lines list a value, such as `// "smhi"   SMHI (Sweden)`,
/// those lines are the possible values instead.
type SettingHelp = (String, String, Vec<(String, String)>);

fn setting_helps(pill_info: &InstalledPill, pill: &str) -> Vec<SettingHelp> {
    let text = folders::read_file(&pill_info.config_path(pill)).ok().flatten().unwrap_or_default();
    let listed_value = |line: &String| {
        let (value, description) = line.strip_prefix('"')?.split_once('"')?;
        description.starts_with("  ").then(|| (value.to_owned(), description.trim().to_owned()))
    };
    let describe_setting = |(key, lines): (String, Vec<String>)| {
        let values: Vec<_> = lines.iter().filter_map(listed_value).collect();
        let has_value_list = values.len() >= 2;
        let help_lines: Vec<_> = lines
            .iter()
            .filter(|l| !has_value_list || listed_value(l).is_none())
            .map(String::as_str)
            .collect();
        (key, help_lines.join(" "), if has_value_list { values } else { Vec::new() })
    };
    edit::comments(&text, "settings").into_iter().map(describe_setting).collect()
}

/// A pill's texts in the user's language, and in English for those that are missing.
pub(crate) struct PillTexts {
    translated: Object,
    english: Object,
}

impl PillTexts {
    fn read(pill_info: &InstalledPill, code: &str) -> Self {
        Self::read_folder(&pill_info.folder, code)
    }

    pub(crate) fn read_folder(folder: &Path, language: &str) -> Self {
        let read_language = |language: &str| {
            let text =
                folders::read_file(&folder.join("languages").join(format!("{language}.json"))).ok().flatten();
            let contents = text.and_then(|t| config::read_object(&t).ok());
            contents.and_then(|f| f.get("text")?.as_object().cloned()).unwrap_or_default()
        };
        let language = if crate::language::is_code(language) { language } else { "en" };
        Self { translated: read_language(language), english: read_language("en") }
    }

    pub(crate) fn text(&self, key: &str) -> Option<String> {
        let non_empty =
            |texts: &Object| texts.get(key)?.as_str().filter(|s| !s.is_empty()).map(ToOwned::to_owned);
        non_empty(&self.translated).or_else(|| non_empty(&self.english))
    }

    fn service_text(&self, pill_info: &InstalledPill) -> String {
        let Some(service) = pill_info.service_description() else { return String::new() };
        self.text("config.serviceText").unwrap_or_else(|| service.into())
    }

    fn setting_text(&self, key: &str, part: &str) -> Option<String> {
        self.text(&if part.is_empty() { format!("setting.{key}") } else { format!("setting.{key}.{part}") })
    }
}
