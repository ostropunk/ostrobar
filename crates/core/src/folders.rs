//! Where things are, as the XDG folders say. The one place that reads them.

use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Folders {
    /// What comes with the bar: `config.default.json`, `themes/`, `languages/`.
    pub shipped: PathBuf,
    /// The user's own, shared with the QML bar: `config.json`, `themes/`.
    pub config: PathBuf,
    /// Where the bar's own pills' programs are: beside the bar's.
    pub programs: PathBuf,
    /// What the bar remembers. Its own, not the QML bar's: two bars never write the same file.
    pub state: PathBuf,
}

impl Folders {
    /// `env` is `std::env::var`, or a test's. `None` when there's no home folder to be found.
    pub fn new(shipped: PathBuf, programs: PathBuf, env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        // (the XDG rules: a path that isn't absolute doesn't count)
        let absolute = |name| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = absolute("HOME");
        let folder = |name, otherwise| absolute(name).or_else(|| Some(home.as_ref()?.join(otherwise)));
        Some(Self {
            shipped,
            programs,
            config: folder("XDG_CONFIG_HOME", ".config")?.join("ostrobar"),
            state: folder("XDG_STATE_HOME", ".local/state")?.join("ostrobar-rs"),
        })
    }

    pub fn user_config(&self) -> PathBuf {
        self.config.join("config.json")
    }

    pub fn default_config(&self) -> PathBuf {
        self.shipped.join("config.default.json")
    }

    /// The user's config as it last worked, kept for a start with a broken one.
    pub fn last_good_config(&self) -> PathBuf {
        self.state.join("config.last-good.json")
    }

    pub fn language(&self, code: &str) -> PathBuf {
        self.shipped.join("languages").join(format!("{code}.json"))
    }

    /// The user's keys, and the presets they're made from.
    pub fn user_keys(&self) -> PathBuf {
        self.config.join("keys.json")
    }

    pub fn preset_keys(&self, vim: bool) -> PathBuf {
        self.shipped.join("keys").join(if vim { "vim.json" } else { "arrows.json" })
    }

    /// Where a pill's folder may be: the user's own goes before the bar's of the same name.
    pub fn pill(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("pills").join(name))
    }

    /// What a pill keeps.
    pub fn pill_state(&self, name: &str) -> PathBuf {
        self.state.join("pills").join(name)
    }

    /// Where a theme may be: the user's own goes before the bar's of the same name.
    pub fn theme(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("themes").join(format!("{name}.json")))
    }
}

/// A file's text; `Ok(None)` when there's no such file. A character that isn't UTF-8 is replaced, so
/// one of them doesn't cost the whole file.
pub fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}
