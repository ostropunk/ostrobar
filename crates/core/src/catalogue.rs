//! Lists every pill the user can choose: those that are installed, and the bar's own pills that could be.

use crate::{Object, config, folders, folders::Folders, pill_settings::PillTexts, pills};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::PathBuf};

/// A pill as it is shown to a user who is choosing. Its texts are in the user's language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AvailablePill {
    pub name: String,
    pub title: String,
    pub description: String,
    /// What the pill provides without being on the bar.
    pub service_text: Option<String>,
    /// What the pill can give to other pills when the user turns it on. Each one has its id and a
    /// description.
    pub extras: Vec<(String, String)>,
    /// The package to install to get the pill. It is `None` if the pill is already installed.
    pub package: Option<String>,
    /// The setting that tells the entries apart, if the pill can be on the bar several times.
    pub id_setting: Option<String>,
    /// The packages that the pill needs.
    pub needed_packages: Vec<String>,
    /// The change that the pill needs in the system. It is only known for an installed pill.
    pub system_script: Option<SystemScript>,
    /// Whether the pill's program has a setup of its own, which runs in a terminal.
    pub has_setup: bool,
}

/// The name of the script in the pill's folder.
const SYSTEM_SCRIPT_NAME: &str = "install.sh";

/// A script that comes with a pill. It runs as root if the user agrees.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemScript {
    pub path: PathBuf,
    /// A file that the script creates. If the file exists, the script has already been run.
    pub created_file: PathBuf,
    pub name: String,
    pub description: String,
    pub question: String,
    pub success_text: String,
    /// What to say if the script has already been run.
    pub already_done_text: String,
}

/// Returns every pill, sorted by name.
pub fn all_pills(folders: &Folders, language: &str) -> Vec<AvailablePill> {
    matching_pills(folders, language, |_| true)
}

/// Returns the pills whose names `is_wanted` accepts. The others aren't read from disk.
pub fn matching_pills(
    folders: &Folders,
    language: &str,
    is_wanted: impl Fn(&str) -> bool,
) -> Vec<AvailablePill> {
    let list_text = folders::read_file(&folders.catalogue_file()).ok().flatten();
    let catalogue = list_text.and_then(|text| config::read_object(&text).ok()).unwrap_or_default();
    let wanted_entries = catalogue.iter().filter(|(name, _)| is_wanted(name));
    let mut pills: BTreeMap<String, AvailablePill> =
        wanted_entries.map(|(name, entry)| (name.clone(), uninstalled_pill(name, entry, language))).collect();
    for name in folders.pill_names().into_iter().filter(|name| is_wanted(name)) {
        pills.insert(name.clone(), installed_pill(folders, name, language));
    }
    pills.into_values().collect()
}

/// Describes an installed pill from its folder.
fn installed_pill(folders: &Folders, name: String, language: &str) -> AvailablePill {
    let pill_config = pills::read_pill_config(folders, &name);
    let folder = folders.pill_folders(&name).into_iter().find(|f| f.is_dir()).unwrap_or_default();
    let texts = PillTexts::read_folder(&folder, language);
    let text_or = |key: &str, default: &Json| {
        texts.text(key).or_else(|| default.as_str().filter(|s| !s.is_empty()).map(Into::into))
    };
    let extras = pill_config.get("extras").and_then(Json::as_object).into_iter().flatten();
    AvailablePill {
        title: texts.text("pill_name").unwrap_or_else(|| name.clone()),
        description: texts.text("description").unwrap_or_default(),
        service_text: pill_config
            .get("serviceText")
            .and_then(|service_text| text_or("config.serviceText", service_text)),
        extras: extras
            .map(|(id, description)| {
                (id.clone(), text_or(&format!("config.extra.{id}"), description).unwrap_or_default())
            })
            .collect(),
        package: None,
        needed_packages: text_list(pill_config.get("dependencies")),
        id_setting: pill_config.get("idSetting").and_then(Json::as_str).map(Into::into),
        has_setup: pill_config.get("setup") == Some(&Json::Bool(true)),
        system_script: pill_config.get("system").and_then(|system| {
            let system_text = |key: &str| texts.text(&format!("system.{key}")).unwrap_or_default();
            Some(SystemScript {
                path: folder.join(SYSTEM_SCRIPT_NAME),
                created_file: system.get("makes")?.as_str()?.into(),
                name: system_text("name"),
                description: system_text("about"),
                question: system_text("ask"),
                success_text: system_text("done"),
                already_done_text: system_text("there"),
            })
        }),
        name,
    }
}

/// Describes a pill that isn't installed, from the list that packaging/pills.py writes.
fn uninstalled_pill(name: &str, entry: &Json, language: &str) -> AvailablePill {
    let translated = |texts: Option<&Json>| {
        let text = texts.and_then(|t| t.get(language).or_else(|| t.get("en")))?;
        text.as_str().map(ToOwned::to_owned)
    };
    let no_extras = Object::new();
    let extras = entry.get("extras").and_then(Json::as_object).unwrap_or(&no_extras);
    AvailablePill {
        name: name.into(),
        title: translated(entry.get("title")).unwrap_or_else(|| name.into()),
        description: translated(entry.get("description")).unwrap_or_default(),
        service_text: translated(entry.get("serviceText")),
        extras: extras
            .iter()
            .map(|(id, descriptions)| (id.clone(), translated(Some(descriptions)).unwrap_or_default()))
            .collect(),
        package: entry.get("package").and_then(Json::as_str).map(Into::into),
        needed_packages: text_list(entry.get("needs")),
        id_setting: entry.get("idSetting").and_then(Json::as_str).map(Into::into),
        system_script: None,
        has_setup: false,
    }
}

fn text_list(list: Option<&Json>) -> Vec<String> {
    list.and_then(Json::as_array).into_iter().flatten().filter_map(|t| Some(t.as_str()?.into())).collect()
}
