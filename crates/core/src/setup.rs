//! The config, the theme and the language together, read from their files.

use crate::{
    Object,
    config::{self, Config, Source, Texts},
    folders::{self, Folders},
    keys::{Keys, Known},
    language::{self, Language},
    problem::Problem,
    text,
    theme::{self, Theme},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Setup {
    pub config: Config,
    pub theme: Theme,
    pub language: Language,
    pub keys: Keys,
    /// The problems with the files, to show in ⚠.
    pub problems: Vec<Problem>,
    pub folders: Folders,
    now: Now,
    /// The texts of the default config, the user's config and the last config that worked, as they were last
    /// read. They are kept for when a file can't be read for a moment.
    texts: [String; 3],
    /// The contents of the theme's and the languages' files from the last time they could be read.
    theme_file: Object,
    /// The colours of a theme that is being made, shown on top of the current theme for now.
    preview: Option<Object>,
    language_file: Object,
    english: Object,
}

/// The theme and language that were chosen with a command for now. The value that the config had at the time
/// is saved with each choice. When the config's value changes, the choice is dropped and the config applies
/// again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Now {
    theme: Option<Choice>,
    language: Option<Choice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Choice {
    name: String,
    /// The value that the config had when the choice was made.
    over: String,
}

/// Returns the value that applies: the one that is chosen for now, or the one in the config.
fn chosen(now: &mut Option<Choice>, config: &str) -> String {
    if now.as_ref().is_some_and(|c| c.over != config) {
        *now = None;
    }
    now.as_ref().map_or(config, |c| &c.name).into()
}

impl Setup {
    pub fn read(folders: Folders) -> Self {
        let config = Config::new(&folders.default_config(), &folders.user_config());
        let now = folders::read(&folders.now()).ok().flatten();
        let mut setup = Self {
            now: now.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
            theme: Theme::new("", &Object::new(), &config),
            config,
            language: Language::default(),
            keys: Keys::default(),
            problems: Vec::new(),
            folders,
            texts: Default::default(),
            theme_file: Object::new(),
            preview: None,
            language_file: Object::new(),
            english: Object::new(),
        };
        setup.again();
        setup
    }

    /// Reads all files again. A file that can't be read now keeps the contents that it had.
    pub fn again(&mut self) {
        let folders = &self.folders;
        for (text, path) in self.texts.iter_mut().zip([
            folders.default_config(),
            folders.user_config(),
            folders.last_good_config(),
        ]) {
            match folders::read(&path) {
                Ok(new) => *text = new.unwrap_or_default(),
                Err(e) => log::warn!("{}: can't be read: {e}", path.display()),
            }
        }
        let [defaults, yours, last_good] = &self.texts;
        self.config.read(Texts { defaults, yours, last_good });
        self.problems = self.config.problems().to_vec();
        self.read_language();
        self.read_theme();
        self.read_keys();
    }

    /// Changes the theme for now. `name` is a theme, or only a scheme. With a scheme, the variant that is as
    /// light or dark as the current theme is used if there is one, and otherwise the first one.
    pub fn wear(&mut self, name: &str) -> Result<(), String> {
        let all = self.folders.themes();
        let same = |v: &&String| self.lightness(v) == Some(self.theme.light);
        let mut variants = all.iter().filter(|t| t.split_once('/').is_some_and(|(scheme, _)| scheme == name));
        let first = variants.clone().next();
        let found = all.iter().find(|t| *t == name).or_else(|| variants.find(same)).or(first);
        let Some(found) = found else { return Err(format!("no theme \"{name}\" ({})", all.join(", "))) };
        self.now.theme = Some(Choice { name: found.clone(), over: self.config.text("theme").into() });
        self.again();
        Ok(())
    }

    /// Changes to the light or the dark variant of the current scheme.
    pub fn wear_light(&mut self, light: bool) -> Result<(), String> {
        if self.theme.light == light {
            return Ok(());
        }
        let scheme = self.theme.name.split('/').next().unwrap_or_default().to_owned();
        let all = self.folders.themes();
        let mut variants = all.iter().filter(|t| t.split_once('/').is_some_and(|(s, _)| s == scheme));
        let found = variants.find(|v| self.lightness(v) == Some(light)).cloned();
        let word = if light { "light" } else { "dark" };
        self.wear(&found.ok_or_else(|| format!("{scheme} has no {word} variant"))?)
    }

    fn lightness(&self, theme: &str) -> Option<bool> {
        match load(&self.folders, theme) {
            Loaded::Read(file) => Some(file.get("light") == Some(&serde_json::Value::Bool(true))),
            _ => None,
        }
    }

    /// Changes the language for now.
    pub fn speak(&mut self, code: &str) -> Result<(), String> {
        if !language::is_code(code) || !self.folders.language(code).is_file() {
            return Err(format!("no language \"{code}\""));
        }
        self.now.language = Some(Choice { name: code.into(), over: self.config.text("language").into() });
        self.again();
        Ok(())
    }

    /// Returns the sizes in "look", with the values that apply now.
    pub fn sizes(&self) -> Vec<theme::Size> {
        theme::sizes(&self.theme_file, &self.config)
    }

    /// Returns the theme for other apps, in the form that `ostrobar-theming` reads. `wallpaper` is the
    /// wallpaper of an automation, while the automation is active.
    pub fn for_apps(&self, wallpaper: Option<&str>) -> Json {
        let object = |v: Option<&Json>| v.and_then(Json::as_object).cloned().unwrap_or_default();
        let mut desktop = object(self.theme_file.get("desktop"));
        let mut font = object(desktop.get("font"));
        for (setting, what) in [("desktop", "family"), ("monospace", "monospace")] {
            let own = self.config.get("fonts", setting).and_then(Json::as_str).map(str::trim);
            if let Some(own) = own.filter(|own| !own.is_empty()) {
                font.insert(what.into(), own.into());
            }
        }
        desktop.insert("font".into(), font.into());
        json!({
            "theme": self.theme.name,
            "light": self.theme.light,
            "colors": self.theme.hexes(),
            "desktop": desktop,
            "barFont": self.theme.font,
            "password": self.language.t("password", &[]),
            "language": self.language.code,
            "locale": self.language.locale,
            "longDate": self.language.long_date,
            "cursor": self.cursor(),
            "wallpaper": {
                "pictures": object(self.config.get("wallpaper", "pictures")),
                "theme": self.theme_file.get("wallpaper"),
                "now": wallpaper,
            },
            "login": self.login(),
            "apps": object(self.config.data().get("themeApps")),
        })
    }

    /// Returns the wallpaper that is shown, which `ostrobar-theming` has a link to, and whose it is. `themes`
    /// is true if it is the theme's own wallpaper. `key` is the entry in the user's "pictures" that applies
    /// to this theme, where the most exact one comes first.
    pub fn wallpaper(&self) -> Json {
        let shown = std::fs::canonicalize(self.folders.theming().join("wallpaper")).unwrap_or_default();
        let pictures = self.config.get("wallpaper", "pictures");
        let name = self.theme.name.as_str();
        let scheme = name.split('/').next().unwrap_or_default();
        let light = if self.theme.light { "light" } else { "dark" };
        let has = |key: &&str| {
            let path = pictures.and_then(|all| all.get(*key)).and_then(Json::as_str);
            path.is_some_and(|path| !path.trim().is_empty())
        };
        let key = [name, scheme, light, "default"].into_iter().find(has).unwrap_or_default();
        let its = self.theme_file.get("wallpaper");
        let says = |key: &str| its.and_then(|its| its.get(key)).and_then(Json::as_str).unwrap_or_default();
        json!({
            "shown": shown,
            "themes": shown.parent().is_some_and(|folder| folder.ends_with("ostrobar/wallpapers")),
            "key": key,
            "credit": says("credit"),
            "licence": says("licence"),
        })
    }

    /// Returns the mouse pointer's colour, outline and theme. For each of them, the user's setting comes
    /// before the theme's.
    fn cursor(&self) -> Json {
        let one = |setting: &str, key: &str| {
            let own = self.config.text(setting).trim();
            let its = self.theme_file.get("cursor").and_then(|its| its.get(key)).and_then(Json::as_str);
            if own.is_empty() { its.unwrap_or_default().to_owned() } else { own.to_owned() }
        };
        json!({
            "color": one("cursorColor", "color"),
            "outline": one("cursorOutline", "outline"),
            "theme": one("cursorTheme", "theme"),
        })
    }

    /// Returns the lines for the login screen, with the names that they have in
    /// theming/apps/sddm/ostrobar/theme.conf.
    fn login(&self) -> Json {
        const WORDS: [(&str, &str); 7] = [
            ("textPassword", "password"),
            ("textLogin", "log_in"),
            ("textFailed", "wrong_password"),
            ("textCaps", "caps_lock_is_on"),
            ("textSuspend", "suspend"),
            ("textReboot", "restart"),
            ("textShutdown", "shut_down"),
        ];
        let mut lines: Object =
            WORDS.iter().map(|(line, key)| ((*line).into(), self.language.t(key, &[]).into())).collect();
        let own = self.config.get("loginScreen", "welcome").and_then(Json::as_str);
        let welcome = own.map_or_else(|| self.language.t("welcome_buddy", &[]), Into::into);
        lines.insert("welcome".into(), welcome.into());
        lines.insert("radius".into(), self.theme.sizes.radius.to_string().into());
        lines.insert("cardRadius".into(), self.theme.sizes.card_radius.to_string().into());
        lines.insert("opacity".into(), self.theme.opacity.to_string().into());
        lines.into()
    }

    /// Drops the theme or language that was chosen for now, because the choice has been written to the
    /// config.
    pub fn no_longer(&mut self, setting: &str) {
        match setting {
            "theme" => self.now.theme = None,
            "language" => self.now.language = None,
            _ => {}
        }
    }

    /// Returns the choices that apply for now as JSON, to be saved in a file.
    pub fn now(&self) -> String {
        serde_json::to_string(&self.now).unwrap_or_default()
    }

    fn read_keys(&mut self) {
        let path = self.folders.user_keys();
        let modes = self.config.data().get("modes").and_then(Json::as_object).into_iter().flatten();
        let known = Known::read(&self.folders, self.config.is_on("keyboardVim"), modes.map(|(name, _)| name));
        match folders::read(&path) {
            Ok(yours) => self.keys.read(&yours.unwrap_or_default(), known, &path),
            Err(e) => log::warn!("{}: can't be read: {e}", path.display()),
        }
        self.problems.extend(self.keys.problems.iter().cloned());
    }

    /// Returns the text of the user's config if it should be saved as the last one that worked, for a start
    /// when the config is broken. It must be readable, and different from the one that is already saved.
    pub fn to_keep(&self) -> Option<&str> {
        let [_, yours, last_good] = &self.texts;
        let good = self.config.source() == Source::Yours && !self.config.is_stale();
        (good && yours != last_good).then_some(yours)
    }

    /// Returns the paths of the files that the setup is read from, whether they exist or not. They are the
    /// files to watch for changes.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files = vec![
            self.folders.default_config(),
            self.folders.user_config(),
            self.folders.language("en"),
            self.folders.user_keys(),
        ];
        files.push(self.folders.language(&self.language.code));
        // The files of the theme, and of all themes that it inherits from.
        let mut names = vec![self.config.text("theme").to_owned(), self.theme.name.clone()];
        let mut next = 0;
        while let Some(name) = names.get(next).cloned() {
            next += 1;
            if !theme::is_name(&name) || names[..next - 1].contains(&name) {
                continue;
            }
            for path in self.folders.theme(&name) {
                let text = folders::read(&path).ok().flatten();
                let file = text.and_then(|text| crate::config::object(&text).ok());
                names.extend(file.and_then(|f| Some(f.get("inherits")?.as_str()?.to_owned())));
                files.push(path);
            }
        }
        files.sort();
        files.dedup();
        files
    }

    fn read_language(&mut self) {
        if let Some(english) = object(&self.folders.language("en")) {
            self.english = english;
        }
        let want = chosen(&mut self.now.language, self.config.text("language"));
        let path = self.folders.language(&want);
        if language::is_code(&want) && path.is_file() {
            // If the file exists but is broken, the language stays as it was. If the language is new, the
            // English texts are used.
            if let Some(file) = object(&path) {
                self.language_file = file;
            } else if self.language.code != want {
                self.language_file = Object::new();
            }
            self.language = Language::new(&want, &self.language_file, &self.english);
            return;
        }
        if !want.is_empty() {
            self.missing("problem.no_language", "language", &want);
        }
        let code = if self.language.code.is_empty() { "en" } else { &self.language.code };
        let file = if code == "en" { &self.english } else { &self.language_file };
        self.language = Language::new(code, file, &self.english);
    }

    fn read_theme(&mut self) {
        let want = chosen(&mut self.now.theme, self.config.text("theme"));
        let mut name = want.clone();
        match load(&self.folders, &want) {
            Loaded::Read(file) => self.theme_file = file,
            // The file exists but is broken. The theme stays as it was, if it is the current one.
            Loaded::Broken if self.theme.name == want => {}
            found => {
                if matches!(found, Loaded::Missing) {
                    self.missing("problem.no_theme", "theme", &want);
                }
                // The current theme stays. When the bar starts there is none, so the default theme is used.
                name.clone_from(&self.theme.name);
                if name.is_empty() {
                    name = self.config.default_text("theme").into();
                    if let Loaded::Read(file) = load(&self.folders, &name) {
                        self.theme_file = file;
                    }
                }
            }
        }
        self.theme = Theme::new(&name, &self.worn(), &self.config);
    }

    fn worn(&self) -> Object {
        match &self.preview {
            Some(preview) => theme::merged(self.theme_file.clone(), preview.clone()),
            None => self.theme_file.clone(),
        }
    }

    /// Shows colours on top of the current theme ([`crate::own_theme::preview`]), or stops doing so with
    /// None.
    pub fn try_on(&mut self, preview: Option<Object>) {
        self.preview = preview;
        self.theme = Theme::new(&self.theme.name, &self.worn(), &self.config);
    }

    pub fn is_tried(&self) -> bool {
        self.preview.is_some()
    }

    /// Returns how the current theme was made in ⚙, or None if it wasn't made there.
    pub fn made(&self) -> Option<&Json> {
        self.theme_file.get("made")
    }

    /// Reports that the config names something that has no file.
    fn missing(&mut self, key: &'static str, setting: &'static str, name: &str) {
        let line = text::line_of(&self.texts[1], setting);
        self.problems.push(Problem {
            fixes: Vec::new(),
            key,
            values: vec![(setting, name.into())],
            file: self.config.path().into(),
            line,
        });
    }
}

enum Loaded {
    Read(Object),
    Missing,
    /// The file exists, but it or a theme that it inherits from can't be read. The reason is in the log.
    Broken,
}

/// Returns the contents of a theme's file together with what it inherits, or None if it can't be read.
pub(crate) fn theme_file(folders: &Folders, name: &str) -> Option<Object> {
    match load(folders, name) {
        Loaded::Read(file) => Some(file),
        _ => None,
    }
}

/// Loads a theme together with what it inherits.
fn load(folders: &Folders, name: &str) -> Loaded {
    let mut files = Vec::new();
    let mut next = Some(name.to_owned());
    let mut seen = Vec::new();
    while let Some(name) = next {
        if seen.contains(&name) {
            log::warn!("theme \"{name}\" inherits itself");
            return Loaded::Broken;
        }
        let path = folders.theme(&name).into_iter().find(|p| theme::is_name(&name) && p.is_file());
        let Some(path) = path else {
            if files.is_empty() {
                return Loaded::Missing;
            }
            log::warn!("theme \"{}\": can't find what it inherits, \"{name}\"", seen.join("\" → \""));
            break;
        };
        let Some(file) = object(&path) else { return Loaded::Broken };
        next = file.get("inherits").and_then(|i| i.as_str()).filter(|i| !i.is_empty()).map(Into::into);
        seen.push(name);
        files.push(file);
    }
    Loaded::Read(files.into_iter().rev().reduce(theme::merged).unwrap_or_default())
}

/// Reads a file that comes with the bar, or a theme's file. If it can't be read, logs the reason and returns
/// None.
fn object(path: &Path) -> Option<Object> {
    let problem = match folders::read(path) {
        Ok(Some(text)) => match config::object(&text) {
            Ok(object) => return Some(object),
            Err(mistake) => format!("can't be read at line {}", mistake.line),
        },
        Ok(None) => "isn't there".into(),
        Err(e) => format!("can't be read: {e}"),
    };
    log::warn!("{}: {problem}", path.display());
    None
}
