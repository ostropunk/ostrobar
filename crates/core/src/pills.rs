//! Which pills are to run, and with what: from the bars' entries and each pill's own folder.

use crate::{Object, config, folders, folders::Folders, layout::Bar};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::PathBuf};

/// A pill's entries: instance → what the user set. Entries with the same settings are one instance, so
/// the same row on two screens is one; the next gets "2" after the pill's name, and so on.
pub type Instances = BTreeMap<String, Object>;

/// Every pill on these bars.
pub fn wanted<'a>(bars: impl IntoIterator<Item = &'a Bar>) -> BTreeMap<String, Instances> {
    let mut out = BTreeMap::<String, Instances>::new();
    for bar in bars {
        for pill in [&bar.start, &bar.center, &bar.end].into_iter().flatten().flat_map(|b| &b.pills) {
            let entries = out.entry(pill.name.clone()).or_default();
            if instance(entries, &pill.settings).is_none() {
                let name = match entries.len() {
                    0 => pill.name.clone(),
                    n => format!("{} {}", pill.name, n + 1),
                };
                entries.insert(name, pill.settings.clone());
            }
        }
    }
    out
}

/// The instance an entry with these settings is.
pub fn instance<'a>(entries: &'a Instances, settings: &Object) -> Option<&'a str> {
    entries.iter().find(|(_, s)| *s == settings).map(|(name, _)| name.as_str())
}

/// A pill that's there to be run.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub folder: PathBuf,
    pub program: PathBuf,
    /// Its `<Name>Config.json`.
    pub about: Object,
}

impl Found {
    /// Its folder is the user's own, else the bar's. Its program is the file `pill` there, else (one of
    /// the bar's) `ostrobar-<name>` beside the bar's own.
    pub fn new(folders: &Folders, name: &str) -> Option<Self> {
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return None;
        }
        let folder = folders.pill(name).into_iter().find(|f| f.is_dir())?;
        let program = [folder.join("pill"), folders.programs.join(format!("ostrobar-{name}"))];
        let program = program.into_iter().find(|p| p.is_file())?;
        let path = folder.join(format!("{}Config.json", capitalized(name)));
        let about = match folders::read(&path) {
            Ok(Some(text)) => config::object(&text).unwrap_or_else(|mistake| {
                log::warn!("{}: can't be read at line {}", path.display(), mistake.line);
                Object::new()
            }),
            Ok(None) => Object::new(),
            Err(e) => {
                log::warn!("{}: can't be read: {e}", path.display());
                Object::new()
            }
        };
        Some(Self { folder, program, about })
    }

    /// Its entries with the defaults filled in, as it's told them.
    pub fn filled(&self, entries: &Instances) -> Instances {
        let defaults = self.about.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let fill = |own: &Object| defaults.clone().into_iter().chain(own.clone()).collect();
        entries.iter().map(|(name, own)| (name.clone(), fill(own))).collect()
    }

    /// Whether it keeps its text on a side bar, or only its icons: the entry's word, else the pill's.
    pub fn side_text(&self, settings: &Object) -> bool {
        settings.get("sideText").or_else(|| self.about.get("sideText")) == Some(&Json::Bool(true))
    }
}

/// "lockKey" → "LockKey".
fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
