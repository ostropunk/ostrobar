//! Lists every pill the user can choose: those that are installed, and the bar's own pills that could be.

use crate::{Object, about::Words, config, folders, folders::Folders, pills};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::PathBuf};

/// A pill as it is shown to a user who is choosing. Its texts are in the user's language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kind {
    pub name: String,
    pub title: String,
    pub about: String,
    /// What the pill provides without being on the bar.
    pub gives: Option<String>,
    /// What the pill can give to other pills when the user turns it on. Each one has its id and a
    /// description.
    pub extras: Vec<(String, String)>,
    /// The package to install to get the pill. It is `None` if the pill is already installed.
    pub package: Option<String>,
    /// The setting that tells the entries apart, if the pill can be on the bar several times.
    pub several: Option<String>,
    /// The packages that the pill needs.
    pub needs: Vec<String>,
    /// The change that the pill needs in the system. It is only known for an installed pill.
    pub system: Option<System>,
    /// Whether the pill's program has a setup of its own, which runs in a terminal.
    pub setup: bool,
}

/// The name of the script in the pill's folder.
const SYSTEM_SCRIPT: &str = "install.sh";

/// A script that comes with a pill. It runs as root if the user agrees.
#[derive(Debug, Clone, PartialEq)]
pub struct System {
    pub script: PathBuf,
    /// A file that the script creates. If the file exists, the script has already been run.
    pub makes: PathBuf,
    pub name: String,
    pub about: String,
    pub ask: String,
    pub done: String,
    /// What to say if the script has already been run.
    pub there: String,
}

/// Returns every pill, sorted by name.
pub fn all(folders: &Folders, language: &str) -> Vec<Kind> {
    some(folders, language, |_| true)
}

/// Returns the pills whose names `wanted` accepts. The others aren't read from disk.
pub fn some(folders: &Folders, language: &str, wanted: impl Fn(&str) -> bool) -> Vec<Kind> {
    let list = folders::read(&folders.catalogue()).ok().flatten();
    let list = list.and_then(|text| config::object(&text).ok()).unwrap_or_default();
    let listed = list.iter().filter(|(name, _)| wanted(name));
    let mut all: BTreeMap<String, Kind> =
        listed.map(|(name, listed)| (name.clone(), listed_one(name, listed, language))).collect();
    for name in folders.pills().into_iter().filter(|name| wanted(name)) {
        all.insert(name.clone(), there(folders, name, language));
    }
    all.into_values().collect()
}

/// Describes an installed pill from its folder.
fn there(folders: &Folders, name: String, language: &str) -> Kind {
    let about = pills::about(folders, &name);
    let folder = folders.pill(&name).into_iter().find(|f| f.is_dir()).unwrap_or_default();
    let words = Words::in_folder(&folder, language);
    let said = |key: &str, otherwise: &Json| {
        words.of(key).or_else(|| otherwise.as_str().filter(|s| !s.is_empty()).map(Into::into))
    };
    let extras = about.get("extras").and_then(Json::as_object).into_iter().flatten();
    Kind {
        title: words.of("pill_name").unwrap_or_else(|| name.clone()),
        about: words.of("description").unwrap_or_default(),
        gives: about.get("service").and_then(|gives| said("config.gives", gives)),
        extras: extras
            .map(|(id, says)| (id.clone(), said(&format!("config.extra.{id}"), says).unwrap_or_default()))
            .collect(),
        package: None,
        needs: texts(about.get("dependencies")),
        several: about.get("several").and_then(Json::as_str).map(Into::into),
        setup: about.get("setup") == Some(&Json::Bool(true)),
        system: about.get("system").and_then(|system| {
            let word = |key: &str| words.of(&format!("system.{key}")).unwrap_or_default();
            Some(System {
                script: folder.join(SYSTEM_SCRIPT),
                makes: system.get("makes")?.as_str()?.into(),
                name: word("name"),
                about: word("about"),
                ask: word("ask"),
                done: word("done"),
                there: word("there"),
            })
        }),
        name,
    }
}

/// Describes a pill that isn't installed, from the list that packaging/pills.py writes.
fn listed_one(name: &str, listed: &Json, language: &str) -> Kind {
    let said = |texts: Option<&Json>| {
        let text = texts.and_then(|t| t.get(language).or_else(|| t.get("en")))?;
        text.as_str().map(ToOwned::to_owned)
    };
    let none = Object::new();
    let extras = listed.get("extras").and_then(Json::as_object).unwrap_or(&none);
    Kind {
        name: name.into(),
        title: said(listed.get("title")).unwrap_or_else(|| name.into()),
        about: said(listed.get("about")).unwrap_or_default(),
        gives: said(listed.get("gives")),
        extras: extras.iter().map(|(id, says)| (id.clone(), said(Some(says)).unwrap_or_default())).collect(),
        package: listed.get("package").and_then(Json::as_str).map(Into::into),
        needs: texts(listed.get("needs")),
        several: listed.get("several").and_then(Json::as_str).map(Into::into),
        system: None,
        setup: false,
    }
}

fn texts(list: Option<&Json>) -> Vec<String> {
    list.and_then(Json::as_array).into_iter().flatten().filter_map(|t| Some(t.as_str()?.into())).collect()
}
