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
        let programs =
            std::env::current_exe().ok().and_then(|program_path| Some(program_path.parent()?.to_path_buf()));
        let programs = programs.ok_or("where this program is isn't known")?;
        let is_shipped_folder = |folder: &PathBuf| folder.join("config.default.json").is_file();
        let shipped = match std::env::var_os("OSTROBAR_SHIPPED") {
            Some(folder) => Some(PathBuf::from(folder)).filter(is_shipped_folder),
            // When installed, the programs are in <prefix>/lib and the files in <prefix>/share. During
            // development, the files are in a folder somewhere above target/.
            None => programs
                .ancestors()
                .flat_map(|folder| [folder.join("share/ostrobar"), folder.to_path_buf()])
                .find(is_shipped_folder),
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
        let absolute_path = |name| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = absolute_path("HOME");
        let xdg_folder = |name, default| absolute_path(name).or_else(|| Some(home.as_ref()?.join(default)));
        Some(Self {
            shipped,
            programs,
            config: xdg_folder("XDG_CONFIG_HOME", ".config")?.join("ostrobar"),
            state: xdg_folder("XDG_STATE_HOME", ".local/state")?.join("ostrobar"),
            data: xdg_folder("XDG_DATA_HOME", ".local/share")?,
        })
    }

    /// Returns the folder with the configs of all programs.
    pub fn all_configs_folder(&self) -> &Path {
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
    pub fn privacy_page(&self) -> PathBuf {
        self.shipped.join("docs/reference/privacy.md")
    }

    pub fn language_file(&self, code: &str) -> PathBuf {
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
    pub fn shortcuts_file(&self) -> PathBuf {
        self.state.join("keys/hyprland.lua")
    }

    /// Returns the path of the rules for what captures hide. The file with the shortcuts loads it, so that the compositor has
    /// the rules as soon as it has read its config.
    pub fn capture_rules_file(&self) -> PathBuf {
        self.state.join("captures/hyprland.lua")
    }

    /// Returns the path of the choices that apply for now, instead of what the config says.
    pub fn temporary_choices_file(&self) -> PathBuf {
        self.state.join("temporary-choices.json")
    }

    /// Returns the path of what the automations did last.
    pub fn automations_file(&self) -> PathBuf {
        self.state.join("automations.json")
    }

    /// Returns the path that remembers which mode's commands were run last.
    pub fn last_mode_file(&self) -> PathBuf {
        self.state.join("mode.json")
    }

    /// Returns the paths of two changelogs: the one that comes with the bar, and a copy from when the bar
    /// last started.
    pub fn changelogs(&self) -> [PathBuf; 2] {
        [self.shipped.join("CHANGELOG.md"), self.state.join("changelog.last.md")]
    }

    /// Returns the path of the news in the last update, taken from the changelog.
    pub fn whats_new_file(&self) -> PathBuf {
        self.state.join("whats-new.md")
    }

    /// Returns the path that remembers which pill each type of data was last sent to, for each pill that
    /// sends.
    pub fn last_receivers_file(&self) -> PathBuf {
        self.state.join("share-last.json")
    }

    /// Returns the folder with the files that give other apps the bar's theme. They are made from the
    /// templates.
    pub fn app_themes_folder(&self) -> PathBuf {
        self.state.join("theme")
    }

    /// Returns the path of the script that builds and loads the bar's plugins for Hyprland.
    pub fn plugin_script(&self) -> PathBuf {
        self.shipped.join("capture/plugin.sh")
    }

    pub fn theme_templates_folder(&self) -> PathBuf {
        self.shipped.join("theming")
    }

    /// Lists the codes of all languages.
    pub fn language_codes(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.shipped.join("languages")).into_iter().flatten().flatten();
        let language_code =
            |file: std::fs::DirEntry| Some(file.file_name().to_str()?.strip_suffix(".json")?.to_owned());
        let mut codes: Vec<_> = files.filter_map(language_code).collect();
        codes.sort();
        codes
    }

    /// Lists all themes, both the bar's and the user's, such as "everforest/dark".
    pub fn theme_names(&self) -> Vec<String> {
        let paths_in =
            |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
        let mut names = Vec::new();
        for scheme_folder in
            [&self.config, &self.shipped].into_iter().flat_map(|f| paths_in(f.join("themes")))
        {
            for theme_file in
                paths_in(scheme_folder.clone()).filter(|v| v.extension().is_some_and(|e| e == "json"))
            {
                if let (Some(scheme), Some(variant)) = (scheme_folder.file_name(), theme_file.file_stem()) {
                    names.push(format!("{}/{}", scheme.display(), variant.display()));
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Lists all pills that have a folder, both the bar's and the user's.
    pub fn pill_names(&self) -> Vec<String> {
        let folders = [&self.config, &self.shipped].map(|f| std::fs::read_dir(f.join("pills")));
        let entries = folders.into_iter().flatten().flatten().flatten();
        let mut names: Vec<_> =
            entries.filter(|f| f.path().is_dir()).filter_map(|f| f.file_name().into_string().ok()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// Returns the path of the list of all pills that can be installed. packaging/pills.py writes it.
    pub fn catalogue_file(&self) -> PathBuf {
        self.shipped.join("pills.json")
    }

    /// Returns the folders where a pill may be. The user's own comes first, and is used instead of one with
    /// the same name that comes with the bar.
    pub fn pill_folders(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("pills").join(name))
    }

    /// Returns the folder with the user's own providers of data.
    pub fn providers_folder(&self) -> PathBuf {
        self.config.join("providers")
    }

    /// Returns the folder where a pill saves its data.
    pub fn pill_state_folder(&self, name: &str) -> PathBuf {
        self.state.join("pills").join(name)
    }

    /// Whether a theme comes with the bar, in any variant.
    pub fn has_shipped_scheme(&self, scheme: &str) -> bool {
        self.shipped.join("themes").join(scheme).is_dir()
    }

    /// Returns the paths where a theme may be. The user's own comes first, and is used instead of one with
    /// the same name that comes with the bar.
    pub fn theme_files(&self, name: &str) -> [PathBuf; 2] {
        [&self.config, &self.shipped].map(|f| f.join("themes").join(format!("{name}.json")))
    }
}

/// Reads a file's text. Returns `Ok(None)` if the file doesn't exist. Bytes that aren't valid UTF-8 are
/// replaced, so that a single one doesn't make the whole file unreadable.
pub fn read_file(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}
