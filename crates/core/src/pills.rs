//! Which pills are to run, and with what: from the bars' entries and each pill's own folder.

use crate::{
    Object, config, folders,
    folders::Folders,
    layout::{Bar, Pill},
    problem::{Problem, Say},
};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

/// Told in its environment to a pill of the simple form, and to a pill's set-up: its settings, as JSON.
pub const SETTINGS: &str = "OSTROBAR_SETTINGS";
/// The same: the user's language.
pub const LANGUAGE: &str = "OSTROBAR_LANG";
/// To a pill of the simple form: how the user has times, dates and temperatures ([`crate::formats::told`]).
pub const FORMATS: &str = "OSTROBAR_FORMATS";
/// To a pill's set-up: the file it makes to have its settings changed, with those that are to be others.
pub const CHANGES: &str = "OSTROBAR_CHANGES";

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

/// And those that run without being on one. One that's on a bar gives the same there. Gives the names of those added.
pub fn add_services(wanted: &mut BTreeMap<String, Instances>, services: &[Pill]) -> BTreeSet<String> {
    let mut added = BTreeSet::new();
    for pill in services {
        if let Entry::Vacant(entry) = wanted.entry(pill.name.clone()) {
            entry.insert([(pill.name.clone(), pill.settings.clone())].into());
            added.insert(pill.name.clone());
        }
    }
    added
}

/// The instance an entry with these settings is.
pub fn instance<'a>(entries: &'a Instances, settings: &Object) -> Option<&'a str> {
    entries.iter().find(|(_, s)| *s == settings).map(|(name, _)| name.as_str())
}

/// How a pill talks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The protocol, all of it: `"api": 1` in its `<Name>Config.json`.
    Full,
    /// `pill.py`'s, as the QML bar has it: it's given one entry's settings when it starts, so each entry
    /// is a program of its own, and other settings start it again.
    Simple,
}

/// What a pill's programs may use together, so that a fault in one harms only itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// MB of memory: over it, it's stopped.
    pub memory: u64,
    /// Per cent of one processor core: over it, it's slowed down.
    pub cpu: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { memory: 512, cpu: 100 }
    }
}

/// A pill that's there to be run.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub folder: PathBuf,
    pub program: PathBuf,
    /// When the program was last changed: a new one is started again.
    pub changed: Option<SystemTime>,
    /// Its `<Name>Config.json`.
    pub about: Object,
}

/// Why a pill can't be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Folder,
    Program,
    /// It's only in `"services"`, and gives nothing without being on the bar.
    Service,
}

impl Missing {
    /// For the ⚠ box. `package`: the one it's in, if it's the bar's own ([`package`]).
    pub fn problem(self, pill: &str, package: Option<String>, file: PathBuf) -> Problem {
        let pill = ("pill", Say::from(pill));
        let (key, values) = match self {
            Self::Folder if let Some(package) = package => {
                ("problem.pill_not_installed", vec![pill, ("package", Say::from(package.as_str()))])
            }
            Self::Folder => ("problem.no_pill", vec![pill]),
            Self::Service => ("problem.pill_no_services", vec![pill]),
            Self::Program => ("problem.pill_no_file", vec![pill, ("file", Say::from("pill"))]),
        };
        Problem { key, values, file, line: None, fixes: Vec::new() }
    }
}

/// The package one of the bar's own pills is in, installed or not. None: there's no such pill, or no list of them (the
/// bar runs from its repository).
pub fn package(folders: &Folders, name: &str) -> Option<String> {
    let text = folders::read(&folders.catalogue()).ok().flatten()?;
    Some(config::object(&text).ok()?.get(name)?.get("package")?.as_str()?.to_owned())
}

/// What a pill's `<Name>Config.json` says, whether it can be run or not.
pub fn about(folders: &Folders, name: &str) -> Object {
    let folder = folders.pill(name).into_iter().find(|f| f.is_dir());
    let text = folder.and_then(|folder| folders::read(&config_path(&folder, name)).ok().flatten());
    text.and_then(|text| config::object(&text).ok()).unwrap_or_default()
}

impl Found {
    /// Its folder is the user's own, else the bar's. Its program is the file `pill` there, else
    /// `pill.py`, else (one of the bar's) `ostrobar-<name>` beside the bar's own.
    pub fn new(folders: &Folders, name: &str) -> Result<Self, Missing> {
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return Err(Missing::Folder);
        }
        let folder = folders.pill(name).into_iter().find(|f| f.is_dir()).ok_or(Missing::Folder)?;
        let program = Self::programs(folders, &folder, name).into_iter().find(|p| p.is_file());
        let program = program.ok_or(Missing::Program)?;
        let path = config_path(&folder, name);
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
        let changed = program.metadata().and_then(|m| m.modified()).ok();
        Ok(Self { folder, program, changed, about })
    }

    fn programs(folders: &Folders, folder: &Path, name: &str) -> [PathBuf; 3] {
        [folder.join("pill"), folder.join("pill.py"), folders.programs.join(format!("ostrobar-{name}"))]
    }

    /// The files a pill is made of, there or not: what to watch.
    pub fn files(folders: &Folders, name: &str) -> Vec<PathBuf> {
        let config = format!("{}Config.json", capitalized(name));
        let each = folders.pill(name).into_iter();
        each.flat_map(|f| Self::programs(folders, &f, name).into_iter().chain([f.join(&config)])).collect()
    }

    pub fn form(&self) -> Form {
        if self.about.get("api").and_then(Json::as_u64).is_some_and(|api| api >= 1) {
            Form::Full
        } else {
            Form::Simple
        }
    }

    /// What it gives without being on the bar, in English; none: nothing.
    pub fn service(&self) -> Option<&str> {
        self.about.get("service").and_then(Json::as_str).filter(|gives| !gives.is_empty())
    }

    /// Python runs it, executable or not.
    pub fn is_python(&self) -> bool {
        self.program.extension().is_some_and(|e| e == "py")
    }

    /// What runs it. `start` makes the command for the program it's given.
    pub fn command(&self, shipped: &Path, start: impl FnOnce(&Path) -> Command) -> Command {
        if !self.is_python() {
            return start(&self.program);
        }
        let mut command = start("python3".as_ref());
        command.arg(&self.program).env("OSTROBAR_SHIPPED", shipped);
        command.env("PYTHONPATH", shipped.join("python")).env("PYTHONDONTWRITEBYTECODE", "1");
        command
    }

    /// Its own "limits" where it needs other ones: `{ "memory": 1024, "cpu": 200 }`.
    pub fn limits(&self) -> Limits {
        let usual = Limits::default();
        let own = |key: &str| {
            self.about.get("limits").and_then(|l| l.get(key)).and_then(Json::as_u64).filter(|n| *n > 0)
        };
        Limits { memory: own("memory").unwrap_or(usual.memory), cpu: own("cpu").unwrap_or(usual.cpu) }
    }

    /// Where its `<Name>Config.json` is.
    pub fn config_path(&self, name: &str) -> PathBuf {
        config_path(&self.folder, name)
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

fn config_path(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{}Config.json", capitalized(name)))
}

/// "lockKey" → "LockKey".
fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
