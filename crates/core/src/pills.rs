//! Which pills to run, and with which settings. This comes from the entries on the bars and from each pill's
//! own folder.

use crate::{
    Object, config, folders,
    folders::Folders,
    layout::{Bar, Pill},
    problem::{Problem, TextValue},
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
pub const SETTINGS_VARIABLE: &str = "OSTROBAR_SETTINGS";
/// The environment variable with the user's language. It is given to pills of the simple form and to a pill's
/// setup.
pub const LANGUAGE_VARIABLE: &str = "OSTROBAR_LANG";
/// The environment variable that tells a pill of the simple form how the user writes times, dates and
/// temperatures ([`crate::formats::formats_for_pill`]).
pub const FORMATS_VARIABLE: &str = "OSTROBAR_FORMATS";
/// The environment variable that gives a pill's setup the path of a file. The setup creates that file to
/// change the pill's settings, and writes the settings to change in it.
pub const CHANGES_VARIABLE: &str = "OSTROBAR_CHANGES";

/// A pill's entries: the name of each instance, and the settings that the user gave it. Entries with the same
/// settings are one instance, so the same row on two screens has one instance of each pill. The first
/// instance has the pill's name, the next one has "2" after the name, and so on.
pub type Instances = BTreeMap<String, Object>;

/// Returns every pill on these bars, with its instances.
pub fn instances_on_bars<'a>(bars: impl IntoIterator<Item = &'a Bar>) -> BTreeMap<String, Instances> {
    let mut instances_by_pill = BTreeMap::<String, Instances>::new();
    for bar in bars {
        for pill in
            [&bar.start, &bar.center, &bar.end].into_iter().flatten().flat_map(|pill_box| &pill_box.pills)
        {
            let instances = instances_by_pill.entry(pill.name.clone()).or_default();
            if instance_name(instances, &pill.settings).is_none() {
                let name = match instances.len() {
                    0 => pill.name.clone(),
                    count => format!("{} {}", pill.name, count + 1),
                };
                instances.insert(name, pill.settings.clone());
            }
        }
    }
    instances_by_pill
}

/// Adds the pills that run for their services without being on a bar. A pill that is already on a bar isn't
/// added, because it provides the same services there. Returns the names of the pills that were added.
pub fn add_service_pills(
    instances_by_pill: &mut BTreeMap<String, Instances>,
    services: &[Pill],
) -> BTreeSet<String> {
    let mut added = BTreeSet::new();
    for pill in services {
        if let Entry::Vacant(entry) = instances_by_pill.entry(pill.name.clone()) {
            entry.insert([(pill.name.clone(), pill.settings.clone())].into());
            added.insert(pill.name.clone());
        }
    }
    added
}

/// Returns the name of the instance with exactly these settings.
pub fn instance_name<'a>(instances: &'a Instances, settings: &Object) -> Option<&'a str> {
    instances
        .iter()
        .find(|(_, instance_settings)| *instance_settings == settings)
        .map(|(name, _)| name.as_str())
}

/// How a pill talks to the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolForm {
    /// The pill uses the whole protocol. It has `"api": 1` in its `<Name>Config.json`.
    Full,
    /// The pill uses the simple form of `pill.py`. It gets the settings of one entry when it starts, so each
    /// entry is a process of its own, and the process is restarted when the settings change.
    Simple,
}

/// The most that all processes of a pill may use together, so that a fault in one pill only harms that pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    /// Memory in MB. A pill that uses more is stopped.
    pub memory_mb: u64,
    /// Processor time in percent of one core. A pill that uses more is slowed down.
    pub cpu_percent: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self { memory_mb: 512, cpu_percent: 100 }
    }
}

/// A pill that exists and can be run.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledPill {
    pub folder: PathBuf,
    pub program: PathBuf,
    /// When the program file was last changed. The pill is restarted when the file is replaced.
    pub changed_at: Option<SystemTime>,
    /// The contents of the pill's `<Name>Config.json`.
    pub config: Object,
}

/// The reason why a pill can't be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingPart {
    Folder,
    Program,
    /// The pill is only listed in `"services"`, but it does nothing unless it is on the bar.
    Service,
}

impl MissingPart {
    /// Returns the problem to show in ⚠. `package` is the package that the pill is in, if it is one of the
    /// bar's own ([`package_name`]).
    pub fn to_problem(self, pill: &str, package: Option<String>, file: PathBuf) -> Problem {
        let pill_value = ("pill", TextValue::from(pill));
        let (key, values) = match self {
            Self::Folder if let Some(package) = package => (
                "problem.pill_not_installed",
                vec![pill_value, ("package", TextValue::from(package.as_str()))],
            ),
            Self::Folder => ("problem.no_pill", vec![pill_value]),
            Self::Service => ("problem.pill_no_services", vec![pill_value]),
            Self::Program => ("problem.pill_no_file", vec![pill_value, ("file", TextValue::from("pill"))]),
        };
        Problem { key, values, file, line: None, fixes: Vec::new() }
    }
}

/// Returns the package that one of the bar's own pills is in, whether it is installed or not. Returns None if
/// there is no such pill, or no list of pills because the bar runs from its repository.
pub fn package_name(folders: &Folders, name: &str) -> Option<String> {
    let text = folders::read_file(&folders.catalogue_file()).ok().flatten()?;
    Some(config::read_object(&text).ok()?.get(name)?.get("package")?.as_str()?.to_owned())
}

/// Returns the contents of a pill's `<Name>Config.json`, whether the pill can be run or not.
pub fn read_pill_config(folders: &Folders, name: &str) -> Object {
    let folder = folders.pill_folders(name).into_iter().find(|folder| folder.is_dir());
    let text = folder.and_then(|folder| folders::read_file(&config_path(&folder, name)).ok().flatten());
    text.and_then(|text| config::read_object(&text).ok()).unwrap_or_default()
}

/// The name on the session bus of the program that gets all notifications.
pub const NOTIFICATIONS_BUS_NAME: &str = "org.freedesktop.Notifications";

/// Whether a pill takes this name on the session bus, which only one program can have at a time.
pub fn takes_bus_name(folders: &Folders, pill: &str, bus_name: &str) -> bool {
    let pill_config = read_pill_config(folders, pill);
    let taken_names = pill_config.get("takes").and_then(Json::as_array);
    taken_names.is_some_and(|names| names.iter().any(|name| name == bus_name))
}

impl InstalledPill {
    /// Finds a pill. The user's own folder for the pill comes before the bar's. The program is the file
    /// `pill` in that folder, otherwise `pill.py`, and otherwise `ostrobar-<name>` in the folder of the bar's
    /// own programs.
    pub fn new(folders: &Folders, name: &str) -> Result<Self, MissingPart> {
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return Err(MissingPart::Folder);
        }
        let folder = folders
            .pill_folders(name)
            .into_iter()
            .find(|folder| folder.is_dir())
            .ok_or(MissingPart::Folder)?;
        let program = Self::possible_programs(folders, &folder, name).into_iter().find(|path| path.is_file());
        let program = program.ok_or(MissingPart::Program)?;
        let path = config_path(&folder, name);
        let config = match folders::read_file(&path) {
            Ok(Some(text)) => config::read_object(&text).unwrap_or_else(|error| {
                log::warn!("{}: can't be read at line {}", path.display(), error.line);
                Object::new()
            }),
            Ok(None) => Object::new(),
            Err(e) => {
                log::warn!("{}: can't be read: {e}", path.display());
                Object::new()
            }
        };
        let changed_at = program.metadata().and_then(|metadata| metadata.modified()).ok();
        Ok(Self { folder, program, changed_at, config })
    }

    fn possible_programs(folders: &Folders, folder: &Path, name: &str) -> [PathBuf; 3] {
        [folder.join("pill"), folder.join("pill.py"), folders.programs.join(format!("ostrobar-{name}"))]
    }

    /// Returns the paths of all files that a pill can consist of, whether they exist or not. They are the
    /// files to watch for changes.
    pub fn possible_files(folders: &Folders, name: &str) -> Vec<PathBuf> {
        let config_name = format!("{}Config.json", capitalized(name));
        let pill_folders = folders.pill_folders(name).into_iter();
        pill_folders
            .flat_map(|folder| {
                Self::possible_programs(folders, &folder, name).into_iter().chain([folder.join(&config_name)])
            })
            .collect()
    }

    pub fn protocol_form(&self) -> ProtocolForm {
        if self.config.get("api").and_then(Json::as_u64).is_some_and(|api| api >= 1) {
            ProtocolForm::Full
        } else {
            ProtocolForm::Simple
        }
    }

    /// Returns what the pill provides without being on the bar, in English, or None if it provides nothing
    /// then.
    pub fn service_description(&self) -> Option<&str> {
        self.config.get("serviceText").and_then(Json::as_str).filter(|description| !description.is_empty())
    }

    /// Whether the pill is run with Python. The file doesn't have to be executable.
    pub fn is_python(&self) -> bool {
        self.program.extension().is_some_and(|extension| extension == "py")
    }

    /// Returns the command that runs the pill. `command_for` makes the command for the program that it is given.
    pub fn command_to_run(&self, shipped: &Path, command_for: impl FnOnce(&Path) -> Command) -> Command {
        if !self.is_python() {
            return command_for(&self.program);
        }
        let mut command = command_for("python3".as_ref());
        command.arg(&self.program).env("OSTROBAR_SHIPPED", shipped);
        command.env("PYTHONPATH", shipped.join("python")).env("PYTHONDONTWRITEBYTECODE", "1");
        command
    }

    /// Returns the pill's limits. A pill that needs other limits than the usual ones has them in "limits": `{
    /// "memory": 1024, "cpu": 200 }`.
    pub fn limits(&self) -> ResourceLimits {
        let default_limits = ResourceLimits::default();
        let own_limit = |key: &str| {
            self.config
                .get("limits")
                .and_then(|limits| limits.get(key))
                .and_then(Json::as_u64)
                .filter(|number| *number > 0)
        };
        ResourceLimits {
            memory_mb: own_limit("memory").unwrap_or(default_limits.memory_mb),
            cpu_percent: own_limit("cpu").unwrap_or(default_limits.cpu_percent),
        }
    }

    /// Returns the path of the pill's `<Name>Config.json`.
    pub fn config_path(&self, name: &str) -> PathBuf {
        config_path(&self.folder, name)
    }

    /// Returns the entries as the pill is told them, with the usual values filled in where the user has set
    /// nothing.
    pub fn with_default_settings(&self, instances: &Instances) -> Instances {
        let defaults = self.config.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let add_defaults =
            |own_settings: &Object| defaults.clone().into_iter().chain(own_settings.clone()).collect();
        instances.iter().map(|(name, own_settings)| (name.clone(), add_defaults(own_settings))).collect()
    }

    /// Whether the pill shows its text on a side bar, and not only its icons. The entry decides, and
    /// otherwise the pill.
    pub fn shows_text_on_side(&self, settings: &Object) -> bool {
        settings.get("sideText").or_else(|| self.config.get("sideText")) == Some(&Json::Bool(true))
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
