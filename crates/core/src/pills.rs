//! Which pills to run, and with which settings. This comes from the entries on the bars and from each pill's
//! own folder.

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

/// The environment variable with the settings as JSON. It is given to pills of the simple form and to a
/// pill's setup.
pub const SETTINGS: &str = "OSTROBAR_SETTINGS";
/// The environment variable with the user's language. It is given to pills of the simple form and to a pill's
/// setup.
pub const LANGUAGE: &str = "OSTROBAR_LANG";
/// The environment variable that tells a pill of the simple form how the user writes times, dates and
/// temperatures ([`crate::formats::told`]).
pub const FORMATS: &str = "OSTROBAR_FORMATS";
/// The environment variable that gives a pill's setup the path of a file. The setup creates that file to
/// change the pill's settings, and writes the settings to change in it.
pub const CHANGES: &str = "OSTROBAR_CHANGES";

/// A pill's entries: the name of each instance, and the settings that the user gave it. Entries with the same
/// settings are one instance, so the same row on two screens has one instance of each pill. The first
/// instance has the pill's name, the next one has "2" after the name, and so on.
pub type Instances = BTreeMap<String, Object>;

/// Returns every pill on these bars, with its instances.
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

/// Adds the pills that run for their services without being on a bar. A pill that is already on a bar isn't
/// added, because it provides the same services there. Returns the names of the pills that were added.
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

/// Returns the name of the instance with exactly these settings.
pub fn instance<'a>(entries: &'a Instances, settings: &Object) -> Option<&'a str> {
    entries.iter().find(|(_, s)| *s == settings).map(|(name, _)| name.as_str())
}

/// How a pill talks to the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The pill uses the whole protocol. It has `"api": 1` in its `<Name>Config.json`.
    Full,
    /// The pill uses the simple form of `pill.py`. It gets the settings of one entry when it starts, so each
    /// entry is a process of its own, and the process is restarted when the settings change.
    Simple,
}

/// The most that all processes of a pill may use together, so that a fault in one pill only harms that pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Memory in MB. A pill that uses more is stopped.
    pub memory: u64,
    /// Processor time in percent of one core. A pill that uses more is slowed down.
    pub cpu: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { memory: 512, cpu: 100 }
    }
}

/// A pill that exists and can be run.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub folder: PathBuf,
    pub program: PathBuf,
    /// When the program file was last changed. The pill is restarted when the file is replaced.
    pub changed: Option<SystemTime>,
    /// The contents of the pill's `<Name>Config.json`.
    pub about: Object,
}

/// The reason why a pill can't be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Folder,
    Program,
    /// The pill is only listed in `"services"`, but it does nothing unless it is on the bar.
    Service,
}

impl Missing {
    /// Returns the problem to show in ⚠. `package` is the package that the pill is in, if it is one of the
    /// bar's own ([`package`]).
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

/// Returns the package that one of the bar's own pills is in, whether it is installed or not. Returns None if
/// there is no such pill, or no list of pills because the bar runs from its repository.
pub fn package(folders: &Folders, name: &str) -> Option<String> {
    let text = folders::read(&folders.catalogue()).ok().flatten()?;
    Some(config::object(&text).ok()?.get(name)?.get("package")?.as_str()?.to_owned())
}

/// Returns the contents of a pill's `<Name>Config.json`, whether the pill can be run or not.
pub fn about(folders: &Folders, name: &str) -> Object {
    let folder = folders.pill(name).into_iter().find(|f| f.is_dir());
    let text = folder.and_then(|folder| folders::read(&config_path(&folder, name)).ok().flatten());
    text.and_then(|text| config::object(&text).ok()).unwrap_or_default()
}

impl Found {
    /// Finds a pill. The user's own folder for the pill comes before the bar's. The program is the file
    /// `pill` in that folder, otherwise `pill.py`, and otherwise `ostrobar-<name>` in the folder of the bar's
    /// own programs.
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

    /// Returns the paths of all files that a pill can consist of, whether they exist or not. They are the
    /// files to watch for changes.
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

    /// Returns what the pill provides without being on the bar, in English, or None if it provides nothing
    /// then.
    pub fn service(&self) -> Option<&str> {
        self.about.get("service").and_then(Json::as_str).filter(|gives| !gives.is_empty())
    }

    /// Whether the pill is run with Python. The file doesn't have to be executable.
    pub fn is_python(&self) -> bool {
        self.program.extension().is_some_and(|e| e == "py")
    }

    /// Returns the command that runs the pill. `start` makes the command for the program that it is given.
    pub fn command(&self, shipped: &Path, start: impl FnOnce(&Path) -> Command) -> Command {
        if !self.is_python() {
            return start(&self.program);
        }
        let mut command = start("python3".as_ref());
        command.arg(&self.program).env("OSTROBAR_SHIPPED", shipped);
        command.env("PYTHONPATH", shipped.join("python")).env("PYTHONDONTWRITEBYTECODE", "1");
        command
    }

    /// Returns the pill's limits. A pill that needs other limits than the usual ones has them in "limits": `{
    /// "memory": 1024, "cpu": 200 }`.
    pub fn limits(&self) -> Limits {
        let usual = Limits::default();
        let own = |key: &str| {
            self.about.get("limits").and_then(|l| l.get(key)).and_then(Json::as_u64).filter(|n| *n > 0)
        };
        Limits { memory: own("memory").unwrap_or(usual.memory), cpu: own("cpu").unwrap_or(usual.cpu) }
    }

    /// Returns the path of the pill's `<Name>Config.json`.
    pub fn config_path(&self, name: &str) -> PathBuf {
        config_path(&self.folder, name)
    }

    /// Returns the entries as the pill is told them, with the usual values filled in where the user has set
    /// nothing.
    pub fn filled(&self, entries: &Instances) -> Instances {
        let defaults = self.about.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let fill = |own: &Object| defaults.clone().into_iter().chain(own.clone()).collect();
        entries.iter().map(|(name, own)| (name.clone(), fill(own))).collect()
    }

    /// Whether the pill shows its text on a side bar, and not only its icons. The entry decides, and
    /// otherwise the pill.
    pub fn side_text(&self, settings: &Object) -> bool {
        settings.get("sideText").or_else(|| self.about.get("sideText")) == Some(&Json::Bool(true))
    }
}

fn config_path(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{}Config.json", capitalized(name)))
}

/// Makes the first letter a capital: "lockKey" becomes "LockKey".
fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
