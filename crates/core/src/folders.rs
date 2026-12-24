//! Knows where the files of the bar are on disk, following the XDG folders.

use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Folders {
    /// The files that come with the bar: `config.default.json`, `themes/`, `languages/`.
    pub shipped: PathBuf,
    /// The user's own files: `config.json`, `themes/`.
    pub config: PathBuf,
    /// The folder with the programs of the bar's own pills. The bar's program is in it too.
    pub programs: PathBuf,
    /// The folder for what the bar remembers. It can't change: the configs of other apps read the theme from
    /// there.
    pub state: PathBuf,
    /// The folder where all programs keep data that isn't settings.
    pub data: PathBuf,
}

impl Folders {
    /// Returns the folders for the program that is running. The other programs are in the same folder as this
    /// one.
    pub fn of_this_program() -> Result<Self, String> {
        let programs = std::env::current_exe().ok().and_then(|own| Some(own.parent()?.to_path_buf()));
        let programs = programs.ok_or("where this program is isn't known")?;
        let is_it = |folder: &PathBuf| folder.join("config.default.json").is_file();
        let shipped = match std::env::var_os("OSTROBAR_SHIPPED") {
            Some(folder) => Some(PathBuf::from(folder)).filter(is_it),
            // When installed, the programs are in <prefix>/lib and the files in <prefix>/share. During
            // development, the files are in a folder somewhere above target/.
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

    /// Works out the folders. `env` reads an environment variable, and a test can pass its own. Returns
    /// `None` if there is no home folder.
    pub fn new(shipped: PathBuf, programs: PathBuf, env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        // The XDG rules say that a path that isn't absolute must be ignored.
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

    /// Returns the folder with the configs of all programs.
    pub fn configs(&self) -> &Path {
        self.config.parent().unwrap_or(&self.config)
    }

    pub fn user_config(&self) -> PathBuf {
        self.config.join("config.json")
    }

    pub fn default_config(&self) -> PathBuf {
        self.shipped.join("config.default.json")
    }

    /// Returns the path of a copy of the user's config from when it last worked. The bar uses it if the
    /// config is broken when it starts.
    pub fn last_good_config(&self) -> PathBuf {
        self.state.join("config.last-good.json")
    }

    /// Returns the path of the page that tells the user what is stored and what is sent.
    pub fn privacy(&self) -> PathBuf {
        self.shipped.join("docs/reference/privacy.md")
    }

    pub fn language(&self, code: &str) -> PathBuf {
        self.shipped.join("languages").join(format!("{code}.json"))
    }

    /// Returns the path of the user's keys. They go over one of the presets from `preset_keys`.
    pub fn user_keys(&self) -> PathBuf {
        self.config.join("keys.json")
    }

    /// Returns the path of a preset: the one with vim's keys, or the one with only the arrow keys.
    pub fn preset_keys(&self, vim: bool) -> PathBuf {
        self.shipped.join("keys").join(if vim { "vim.json" } else { "arrows.json" })
    }

    /// Returns the path of the bar's own shortcuts, which work anywhere on the desktop.
    pub fn desktop_keys(&self) -> PathBuf {
        self.shipped.join("keys/hyprland.json")
    }

    /// Returns the path of the shortcuts in the form that the compositor reads. The bar writes this file.
    pub fn shortcuts(&self) -> PathBuf {
        self.state.join("keys/hyprland.lua")
    }

    /// Returns the path of the choices that apply for now, instead of what the config says.
    pub fn now(&self) -> PathBuf {
        self.state.join("now.json")
    }

    /// Returns the path of what the automations did last.
    pub fn automations(&self) -> PathBuf {
        self.state.join("automations.json")
    }

    /// Returns the path that remembers which mode's commands were run last.
    pub fn mode(&self) -> PathBuf {
        self.state.join("mode.json")
    }

    /// Returns the paths of two changelogs: the one that comes with the bar, and a copy from when the bar
    /// last started.
    pub fn changelog(&self) -> [PathBuf; 2] {
        [self.shipped.join("CHANGELOG.md"), self.state.join("changelog.last.md")]
    }

    /// Returns the path of the news in the last update, taken from the changelog.
    pub fn whats_new(&self) -> PathBuf {
        self.state.join("whats-new.md")
    }

    /// Returns the path that remembers which pill each type of data was last sent to, for each pill that
    /// sends.
    pub fn share_last(&self) -> PathBuf {
        self.state.join("share-last.json")
    }

    /// Returns the folder with the files that give other apps the bar's theme. They are made from the
    /// templates.
    pub fn theming(&self) -> PathBuf {
        self.state.join("theme")
    }

    /// Returns the path of the script that builds and loads the bar's plugins for Hyprland.
    pub fn plugin_script(&self) -> PathBuf {
        self.shipped.join("capture/plugin.sh")
    }

    pub fn templates(&self) -> PathBuf {
        self.shipped.join("theming")
    }

    /// Lists the codes of all languages.
    pub fn languages(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.shipped.join("languages")).into_iter().flatten().flatten();
        let code =
            |file: std::fs::DirEntry| Some(file.file_name().to_str()?.strip_suffix(".json")?.to_owned());
        let mut all: Vec<_> = files.filter_map(code).collect();
        all.sort();
        all
    }

    /// Lists all themes, both the bar's and the user's, such as "everforest/dark".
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

    /// Lists all pills that have a folder, both the bar's and the user's.
    pub fn pills(&self) -> Vec<String> {
        let folders = [&self.config, &self.shipped].map(|f| std::fs::read_dir(f.join("pills")));
        let all = folders.into_iter().flatten().flatten().flatten();
        let mut all: Vec<_> =
            all.filter(|f| f.path().is_dir()).filter_map(|f| f.file_name().into_string().ok()).collect();
        all.sort();
        all.dedup();
        all
    }

    /// Returns the path of the list of all pills that can be installed. packaging/pills.py writes it.
    pub fn catalogue(&self) -> PathBuf {
        self.shipped.join("pills.json")
    }

    /// Returns the folders where a pill may be. The user's own comes first, and is used instead of one with
    /// the same name that comes with the bar.
    pub fn pill(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("pills").join(name))
    }

    /// Returns the folder with the user's own providers of data.
    pub fn providers(&self) -> PathBuf {
        self.config.join("providers")
    }

    /// Returns the folder where a pill saves its data.
    pub fn pill_state(&self, name: &str) -> PathBuf {
        self.state.join("pills").join(name)
    }

    /// Whether a theme comes with the bar, in any variant.
    pub fn ships_scheme(&self, scheme: &str) -> bool {
        self.shipped.join("themes").join(scheme).is_dir()
    }

    /// Returns the paths where a theme may be. The user's own comes first, and is used instead of one with
    /// the same name that comes with the bar.
    pub fn theme(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("themes").join(format!("{name}.json")))
    }
}

/// Reads a file's text. Returns `Ok(None)` if the file doesn't exist. Bytes that aren't valid UTF-8 are
/// replaced, so that a single one doesn't make the whole file unreadable.
pub fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}
