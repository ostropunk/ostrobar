//! Every pill there is to choose from: those that are there, and the bar's own that could be installed.

use crate::{Object, about::Words, config, folders, folders::Folders, pills};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::PathBuf};

/// A pill, as it's shown to who chooses: its texts in their language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kind {
    pub name: String,
    pub title: String,
    pub about: String,
    /// What it gives without being on the bar.
    pub gives: Option<String>,
    /// What it gives other pills when that's turned on: the id, and what it is.
    pub extras: Vec<(String, String)>,
    /// The package it comes in, while it isn't installed.
    pub package: Option<String>,
    /// There may be many, told apart by this setting.
    pub several: Option<String>,
    /// The packages it needs.
    pub needs: Vec<String>,
    /// What it needs of the system; only said of one that's installed.
    pub system: Option<System>,
    /// Its program has a set-up of its own, in a terminal.
    pub setup: bool,
}

/// In the pill's folder.
const SYSTEM_SCRIPT: &str = "install.sh";

/// A pill's own script, run as root when the user says yes.
#[derive(Debug, Clone, PartialEq)]
pub struct System {
    pub script: PathBuf,
    /// A file it makes: it's been run.
    pub makes: PathBuf,
    pub name: String,
    pub about: String,
    pub ask: String,
    pub done: String,
    pub there: String,
}

/// By their names.
pub fn all(folders: &Folders, language: &str) -> Vec<Kind> {
    some(folders, language, |_| true)
}

/// Those that are wanted: the others aren't read.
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

/// One that's there: from its folder.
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

/// One that isn't: as packaging/pills.py wrote it.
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
