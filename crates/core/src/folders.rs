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
    /// What the bar remembers. (The QML bar had the same folder, so what reads the theme from there goes on doing so.)
    pub state: PathBuf,
    /// Every program's, for what isn't settings.
    pub data: PathBuf,
}

impl Folders {
    /// Those of the program that runs: the others' are beside it.
    pub fn of_this_program() -> Result<Self, String> {
        let programs = std::env::current_exe().ok().and_then(|own| Some(own.parent()?.to_path_buf()));
        let programs = programs.ok_or("where this program is isn't known")?;
        let is_it = |folder: &PathBuf| folder.join("config.default.json").is_file();
        let shipped = match std::env::var_os("OSTROBAR_SHIPPED") {
            Some(folder) => Some(PathBuf::from(folder)).filter(is_it),
            // installed: <prefix>/lib and <prefix>/share; being developed: somewhere over target/
            None => programs
                .ancestors()
                .flat_map(|folder| [folder.join("share/ostrobar"), folder.to_path_buf()])
                .find(is_it),
        };
        let shipped = shipped.ok_or(
            "config.default.json, themes/ and languages/ aren't found: set OSTROBAR_SHIPPED to their folder",
        )?;
        Self::new(shipped, programs, |name| std::env::var(name).ok())
            .ok_or_else(|| "no home folder: HOME isn't set".into())
    }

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
            state: folder("XDG_STATE_HOME", ".local/state")?.join("ostrobar"),
            data: folder("XDG_DATA_HOME", ".local/share")?,
        })
    }

    /// Every program's configs.
    pub fn configs(&self) -> &Path {
        self.config.parent().unwrap_or(&self.config)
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

    /// What's kept and what's sent, to be read.
    pub fn privacy(&self) -> PathBuf {
        self.shipped.join("docs/reference/privacy.md")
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

    /// The bar's own shortcuts on the desktop.
    pub fn desktop_keys(&self) -> PathBuf {
        self.shipped.join("keys/hyprland.json")
    }

    /// The shortcuts as the compositor reads them, written by the bar.
    pub fn shortcuts(&self) -> PathBuf {
        self.state.join("keys/hyprland.lua")
    }

    /// What's chosen for now, over the config.
    pub fn now(&self) -> PathBuf {
        self.state.join("now.json")
    }

    /// What the automations did last.
    pub fn automations(&self) -> PathBuf {
        self.state.join("automations.json")
    }

    /// The mode whose commands were run last.
    pub fn mode(&self) -> PathBuf {
        self.state.join("mode.json")
    }

    /// What changed from one version to the next, and as it was when the bar last started.
    pub fn changelog(&self) -> [PathBuf; 2] {
        [self.shipped.join("CHANGELOG.md"), self.state.join("changelog.last.md")]
    }

    /// What came with the last update that the changelog tells of.
    pub fn whats_new(&self) -> PathBuf {
        self.state.join("whats-new.md")
    }

    /// Where each pill sent each type last.
    pub fn share_last(&self) -> PathBuf {
        self.state.join("share-last.json")
    }

    /// The other apps' files in the bar's theme, and what they're made from.
    pub fn theming(&self) -> PathBuf {
        self.state.join("theme")
    }

    /// The script that builds and loads the capture plugin.
    pub fn capture_plugin(&self) -> PathBuf {
        self.shipped.join("capture/plugin.sh")
    }

    pub fn templates(&self) -> PathBuf {
        self.shipped.join("theming")
    }

    /// Every language there is, by its code.
    pub fn languages(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.shipped.join("languages")).into_iter().flatten().flatten();
        let code =
            |file: std::fs::DirEntry| Some(file.file_name().to_str()?.strip_suffix(".json")?.to_owned());
        let mut all: Vec<_> = files.filter_map(code).collect();
        all.sort();
        all
    }

    /// Every theme there is, "everforest/dark": the bar's and the user's.
    pub fn themes(&self) -> Vec<String> {
        let files =
            |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
        let mut all = Vec::new();
        for scheme in [&self.config, &self.shipped].into_iter().flat_map(|f| files(f.join("themes"))) {
            for variant in files(scheme.clone()).filter(|v| v.extension().is_some_and(|e| e == "json")) {
                if let (Some(scheme), Some(variant)) = (scheme.file_name(), variant.file_stem()) {
                    all.push(format!("{}/{}", scheme.display(), variant.display()));
                }
            }
        }
        all.sort();
        all.dedup();
        all
    }

    /// Every pill there's a folder for, the bar's and the user's.
    pub fn pills(&self) -> Vec<String> {
        let folders = [&self.config, &self.shipped].map(|f| std::fs::read_dir(f.join("pills")));
        let all = folders.into_iter().flatten().flatten().flatten();
        let mut all: Vec<_> = all.filter_map(|f| f.file_name().into_string().ok()).collect();
        all.sort();
        all.dedup();
        all
    }

    /// Every pill that could be installed: packaging/pills.py.
    pub fn catalogue(&self) -> PathBuf {
        self.shipped.join("pills.json")
    }

    /// Where a pill's folder may be: the user's own goes before the bar's of the same name.
    pub fn pill(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("pills").join(name))
    }

    /// What a pill keeps.
    pub fn pill_state(&self, name: &str) -> PathBuf {
        self.state.join("pills").join(name)
    }

    /// One of the bar's own themes, in any variant.
    pub fn ships_scheme(&self, scheme: &str) -> bool {
        self.shipped.join("themes").join(scheme).is_dir()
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
