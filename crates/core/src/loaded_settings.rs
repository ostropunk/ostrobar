//! The config, the theme and the language together, read from their files.

use crate::{
    Object,
    config::{self, Config, ConfigTexts, Source},
    folders::{self, Folders},
    json_text,
    keys::{DefaultKeys, Keys},
    language::{self, Language},
    problem::Problem,
    theme::{self, Theme},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LoadedSettings {
    pub config: Config,
    pub theme: Theme,
    pub language: Language,
    pub keys: Keys,
    /// The problems with the files, to show in ⚠.
    pub problems: Vec<Problem>,
    pub folders: Folders,
    temporary_choices: TemporaryChoices,
    /// The texts of the default config, the user's config and the last config that worked, as they were last
    /// read. They are kept for when a file can't be read for a moment.
    config_texts: [String; 3],
    /// The contents of the theme's and the languages' files from the last time they could be read.
    theme_file: Object,
    /// The colours of a theme that is being made, shown on top of the current theme for now.
    theme_preview: Option<Object>,
    language_file: Object,
    english: Object,
}

/// The theme and language that were chosen with a command for now. The value that the config had at the time
/// is saved with each choice. When the config's value changes, the choice is dropped and the config applies
/// again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct TemporaryChoices {
    theme: Option<TemporaryChoice>,
    language: Option<TemporaryChoice>,
}

impl TemporaryChoices {
    /// Reads the choices that were saved before a restart. If the file of a theme or a language is gone, the choice is
    /// dropped, so that the config applies.
    fn read(folders: &Folders) -> Self {
        let saved_choices = folders::read_file(&folders.temporary_choices_file()).ok().flatten();
        let mut choices: Self =
            saved_choices.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        choices.theme.take_if(|theme| read_theme_file(folders, &theme.name).is_none());
        choices.language.take_if(|language| {
            !language::is_code(&language.name)
                || read_object(&folders.language_file(&language.name)).is_none()
        });
        choices
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TemporaryChoice {
    name: String,
    /// The value that the config had when the choice was made.
    over: String,
}

/// Returns the value that applies: the one that is chosen for now, or the one in the config.
fn name_that_applies(temporary_choice: &mut Option<TemporaryChoice>, config_name: &str) -> String {
    if temporary_choice.as_ref().is_some_and(|choice| choice.over != config_name) {
        *temporary_choice = None;
    }
    temporary_choice.as_ref().map_or(config_name, |choice| &choice.name).into()
}

impl LoadedSettings {
    pub fn read(folders: Folders) -> Self {
        let config = Config::new(&folders.default_config(), &folders.user_config());
        let mut loaded_settings = Self {
            temporary_choices: TemporaryChoices::read(&folders),
            theme: Theme::new("", &Object::new(), &config),
            config,
            language: Language::default(),
            keys: Keys::default(),
            problems: Vec::new(),
            folders,
            config_texts: Default::default(),
            theme_file: Object::new(),
            theme_preview: None,
            language_file: Object::new(),
            english: Object::new(),
        };
        loaded_settings.reload();
        loaded_settings
    }

    /// Reads all files again. A file that can't be read now keeps the contents that it had.
    pub fn reload(&mut self) {
        let folders = &self.folders;
        for (text, path) in self.config_texts.iter_mut().zip([
            folders.default_config(),
            folders.user_config(),
            folders.last_good_config(),
        ]) {
            match folders::read_file(&path) {
                Ok(new_text) => *text = new_text.unwrap_or_default(),
                Err(e) => log::warn!("{}: can't be read: {e}", path.display()),
            }
        }
        let [defaults, user_config, last_good] = &self.config_texts;
        self.config.read(ConfigTexts { defaults, user: user_config, last_good });
        self.problems = self.config.problems().to_vec();
        self.read_language();
        self.read_theme();
        self.read_keys();
    }

    /// Changes the theme for now. `name` is a theme, or only a scheme. With a scheme, the variant that is as
    /// light or dark as the current theme is used if there is one, and otherwise the first one.
    pub fn choose_theme_for_now(&mut self, name: &str) -> Result<(), String> {
        let themes = self.folders.theme_names();
        let is_same_lightness = |theme: &&String| self.is_theme_light(theme) == Some(self.theme.is_light);
        let mut variants =
            themes.iter().filter(|theme| theme.split_once('/').is_some_and(|(scheme, _)| scheme == name));
        let first_variant = variants.clone().next();
        let found_theme = themes
            .iter()
            .find(|theme| *theme == name)
            .or_else(|| variants.find(is_same_lightness))
            .or(first_variant);
        let Some(found_theme) = found_theme else {
            return Err(format!("no theme \"{name}\" ({})", themes.join(", ")));
        };
        self.temporary_choices.theme = Some(TemporaryChoice {
            name: found_theme.clone(),
            over: self.config.text_setting("theme").into(),
        });
        self.reload();
        Ok(())
    }

    /// Changes to the light or the dark variant of the current scheme.
    pub fn choose_variant_for_now(&mut self, is_light: bool) -> Result<(), String> {
        if self.theme.is_light == is_light {
            return Ok(());
        }
        let scheme = self.theme.name.split('/').next().unwrap_or_default().to_owned();
        let themes = self.folders.theme_names();
        let mut variants = themes
            .iter()
            .filter(|theme| theme.split_once('/').is_some_and(|(theme_scheme, _)| theme_scheme == scheme));
        let other_variant = variants.find(|theme| self.is_theme_light(theme) == Some(is_light)).cloned();
        let variant_word = if is_light { "light" } else { "dark" };
        self.choose_theme_for_now(
            &other_variant.ok_or_else(|| format!("{scheme} has no {variant_word} variant"))?,
        )
    }

    fn is_theme_light(&self, theme: &str) -> Option<bool> {
        match load_theme(&self.folders, theme) {
            LoadedTheme::Read(file) => Some(file.get("light") == Some(&serde_json::Value::Bool(true))),
            _ => None,
        }
    }

    /// Changes the language for now.
    pub fn choose_language_for_now(&mut self, code: &str) -> Result<(), String> {
        if !language::is_code(code) || !self.folders.language_file(code).is_file() {
            return Err(format!("no language \"{code}\""));
        }
        self.temporary_choices.language =
            Some(TemporaryChoice { name: code.into(), over: self.config.text_setting("language").into() });
        self.reload();
        Ok(())
    }

    /// Returns the sizes in "look", with the values that apply now.
    pub fn look_sizes(&self) -> Vec<theme::LookSize> {
        theme::look_sizes(&self.theme_file, &self.config)
    }

    /// Returns the theme for other apps, in the form that `ostrobar-theming` reads. `wallpaper` is the
    /// wallpaper of an automation, while the automation is active.
    pub fn theme_for_apps(&self, wallpaper: Option<&str>) -> Json {
        let object_or_empty =
            |value: Option<&Json>| value.and_then(Json::as_object).cloned().unwrap_or_default();
        let mut desktop = object_or_empty(self.theme_file.get("desktop"));
        let mut font = object_or_empty(desktop.get("font"));
        for (setting, font_key) in [("desktop", "family"), ("monospace", "monospace")] {
            let own_font = self.config.get("fonts", setting).and_then(Json::as_str).map(str::trim);
            if let Some(own_font) = own_font.filter(|font_name| !font_name.is_empty()) {
                font.insert(font_key.into(), own_font.into());
            }
        }
        desktop.insert("font".into(), font.into());
        json!({
            "theme": self.theme.name,
            "light": self.theme.is_light,
            "colors": self.theme.colors_as_hex(),
            "desktop": desktop,
            "barFont": self.theme.font,
            "passwordLabel": self.language.t("password", &[]),
            "language": self.language.code,
            "locale": self.language.locale,
            "longDate": self.language.long_date,
            "cursor": self.cursor_settings(),
            "wallpaper": {
                "pictures": object_or_empty(self.config.get("wallpaper", "pictures")),
                "theme": self.theme_file.get("wallpaper"),
                "fromAutomation": wallpaper,
            },
            "login": self.login_screen_settings(),
            "apps": object_or_empty(self.config.all_settings().get("themeApps")),
        })
    }

    /// Returns the wallpaper that is shown, which `ostrobar-theming` has a link to, and whose it is.
    /// `isFromTheme` is true if it is the theme's own wallpaper. `pictureKey` is the entry in the user's
    /// "pictures" that applies to this theme, where the most exact one comes first.
    pub fn wallpaper_info(&self) -> Json {
        let shown_path =
            std::fs::canonicalize(self.folders.app_themes_folder().join("wallpaper")).unwrap_or_default();
        let pictures = self.config.get("wallpaper", "pictures");
        let name = self.theme.name.as_str();
        let scheme = name.split('/').next().unwrap_or_default();
        let light = if self.theme.is_light { "light" } else { "dark" };
        let has_picture = |key: &&str| {
            let path = pictures.and_then(|pictures| pictures.get(*key)).and_then(Json::as_str);
            path.is_some_and(|path| !path.trim().is_empty())
        };
        let key = [name, scheme, light, "default"].into_iter().find(has_picture).unwrap_or_default();
        let theme_wallpaper = self.theme_file.get("wallpaper");
        let wallpaper_text = |key: &str| {
            theme_wallpaper
                .and_then(|wallpaper| wallpaper.get(key))
                .and_then(Json::as_str)
                .unwrap_or_default()
        };
        json!({
            "picturePath": shown_path,
            "isFromTheme": shown_path.parent().is_some_and(|folder| folder.ends_with("ostrobar/wallpapers")),
            "pictureKey": key,
            "credit": wallpaper_text("credit"),
            "licence": wallpaper_text("licence"),
        })
    }

    /// Returns the mouse cursor's colour, outline and theme. For each of them, the user's setting comes
    /// before the theme's.
    fn cursor_settings(&self) -> Json {
        let cursor_setting = |setting: &str, key: &str| {
            let own_value = self.config.text_setting(setting).trim();
            let theme_value = self
                .theme_file
                .get("cursor")
                .and_then(|theme_cursor| theme_cursor.get(key))
                .and_then(Json::as_str);
            if own_value.is_empty() {
                theme_value.unwrap_or_default().to_owned()
            } else {
                own_value.to_owned()
            }
        };
        json!({
            "color": cursor_setting("cursorColor", "color"),
            "outline": cursor_setting("cursorOutline", "outline"),
            "theme": cursor_setting("cursorTheme", "theme"),
        })
    }

    /// Returns the lines for the login screen, with the names that they have in
    /// theming/apps/sddm/ostrobar/theme.conf.
    fn login_screen_settings(&self) -> Json {
        const TEXT_KEYS: [(&str, &str); 7] = [
            ("textPassword", "password"),
            ("textLogin", "log_in"),
            ("textFailed", "wrong_password"),
            ("textCaps", "caps_lock_is_on"),
            ("textSuspend", "suspend"),
            ("textReboot", "restart"),
            ("textShutdown", "shut_down"),
        ];
        let mut lines: Object =
            TEXT_KEYS.iter().map(|(line, key)| ((*line).into(), self.language.t(key, &[]).into())).collect();
        let own_welcome = self.config.get("loginScreenTexts", "welcome").and_then(Json::as_str);
        let welcome = own_welcome.map_or_else(|| self.language.t("welcome_buddy", &[]), Into::into);
        lines.insert("welcome".into(), welcome.into());
        lines.insert("radius".into(), self.theme.sizes.radius.to_string().into());
        lines.insert("cardRadius".into(), self.theme.sizes.card_radius.to_string().into());
        lines.insert("opacity".into(), self.theme.opacity.to_string().into());
        lines.into()
    }

    /// Drops the theme or language that was chosen for now, because the choice has been written to the
    /// config.
    pub fn drop_temporary_choice(&mut self, setting: &str) {
        match setting {
            "theme" => self.temporary_choices.theme = None,
            "language" => self.temporary_choices.language = None,
            _ => {}
        }
    }

    /// Returns the choices that apply for now as JSON, to be saved in a file.
    pub fn temporary_choices_json(&self) -> String {
        serde_json::to_string(&self.temporary_choices).unwrap_or_default()
    }

    fn read_keys(&mut self) {
        let path = self.folders.user_keys();
        let modes = self.config.all_settings().get("modes").and_then(Json::as_object).into_iter().flatten();
        let default_keys =
            DefaultKeys::read(&self.folders, self.config.is_on("keyboardVim"), modes.map(|(name, _)| name));
        match folders::read_file(&path) {
            Ok(user_keys) => self.keys.read(&user_keys.unwrap_or_default(), default_keys, &path),
            Err(e) => log::warn!("{}: can't be read: {e}", path.display()),
        }
        self.problems.extend(self.keys.problems.iter().cloned());
    }

    /// Returns the text of the user's config if it should be saved as the last one that worked, for a start
    /// when the config is broken. It must be readable, and different from the one that is already saved.
    pub fn config_to_save(&self) -> Option<&str> {
        let [_, user_config, last_good] = &self.config_texts;
        let is_working = self.config.source() == Source::User && !self.config.is_stale();
        (is_working && user_config != last_good).then_some(user_config)
    }

    /// Returns the paths of the files that the setup is read from, whether they exist or not. They are the
    /// files to watch for changes.
    pub fn watched_files(&self) -> Vec<PathBuf> {
        let mut files = vec![
            self.folders.default_config(),
            self.folders.user_config(),
            self.folders.language_file("en"),
            self.folders.user_keys(),
        ];
        files.push(self.folders.language_file(&self.language.code));
        // The files of the theme, and of all themes that it inherits from.
        let mut theme_names = vec![self.config.text_setting("theme").to_owned(), self.theme.name.clone()];
        let mut next_index = 0;
        while let Some(name) = theme_names.get(next_index).cloned() {
            next_index += 1;
            if !theme::is_theme_name(&name) || theme_names[..next_index - 1].contains(&name) {
                continue;
            }
            for path in self.folders.theme_files(&name) {
                let text = folders::read_file(&path).ok().flatten();
                let file = text.and_then(|text| crate::config::read_object(&text).ok());
                theme_names.extend(file.and_then(|file| Some(file.get("inherits")?.as_str()?.to_owned())));
                files.push(path);
            }
        }
        files.sort();
        files.dedup();
        files
    }

    fn read_language(&mut self) {
        if let Some(english) = read_object(&self.folders.language_file("en")) {
            self.english = english;
        }
        let wanted_code =
            name_that_applies(&mut self.temporary_choices.language, self.config.text_setting("language"));
        let path = self.folders.language_file(&wanted_code);
        if language::is_code(&wanted_code) && path.is_file() {
            // If the file exists but is broken, the language stays as it was. If the language is new, the
            // English texts are used.
            if let Some(file) = read_object(&path) {
                self.language_file = file;
            } else if self.language.code != wanted_code {
                self.language_file = Object::new();
            }
            self.language = Language::new(&wanted_code, &self.language_file, &self.english);
            return;
        }
        if !wanted_code.is_empty() {
            self.report_missing("problem.no_language", "language", &wanted_code);
        }
        let code = if self.language.code.is_empty() { "en" } else { &self.language.code };
        let file = if code == "en" { &self.english } else { &self.language_file };
        self.language = Language::new(code, file, &self.english);
    }

    fn read_theme(&mut self) {
        let wanted_name =
            name_that_applies(&mut self.temporary_choices.theme, self.config.text_setting("theme"));
        let mut name = wanted_name.clone();
        match load_theme(&self.folders, &wanted_name) {
            LoadedTheme::Read(file) => self.theme_file = file,
            // The file exists but is broken. The theme stays as it was, if it is the current one.
            LoadedTheme::Broken if self.theme.name == wanted_name => {}
            not_loaded => {
                if matches!(not_loaded, LoadedTheme::Missing) {
                    self.report_missing("problem.no_theme", "theme", &wanted_name);
                }
                // The current theme stays. When the bar starts there is none, so the default theme is used.
                name.clone_from(&self.theme.name);
                if name.is_empty() {
                    name = self.config.default_text("theme").into();
                    if let LoadedTheme::Read(file) = load_theme(&self.folders, &name) {
                        self.theme_file = file;
                    }
                }
            }
        }
        self.theme = Theme::new(&name, &self.theme_file_with_preview(), &self.config);
    }

    fn theme_file_with_preview(&self) -> Object {
        match &self.theme_preview {
            Some(preview) => theme::merge_objects(self.theme_file.clone(), preview.clone()),
            None => self.theme_file.clone(),
        }
    }

    /// Shows colours on top of the current theme ([`crate::own_theme::read_preview`]), or stops doing so with
    /// None.
    pub fn set_theme_preview(&mut self, preview: Option<Object>) {
        self.theme_preview = preview;
        self.theme = Theme::new(&self.theme.name, &self.theme_file_with_preview(), &self.config);
    }

    pub fn has_theme_preview(&self) -> bool {
        self.theme_preview.is_some()
    }

    /// Returns how the current theme was made in ⚙, or None if it wasn't made there.
    pub fn theme_origin(&self) -> Option<&Json> {
        self.theme_file.get("recipe")
    }

    /// Reports that the config names something that has no file.
    fn report_missing(&mut self, key: &'static str, setting: &'static str, name: &str) {
        let line = json_text::line_of_key(&self.config_texts[1], setting);
        self.problems.push(Problem {
            fixes: Vec::new(),
            key,
            values: vec![(setting, name.into())],
            file: self.config.user_path().into(),
            line,
        });
    }
}

enum LoadedTheme {
    Read(Object),
    Missing,
    /// The file exists, but it or a theme that it inherits from can't be read. The reason is in the log.
    Broken,
}

/// Returns the contents of a theme's file together with what it inherits, or None if it can't be read.
pub(crate) fn read_theme_file(folders: &Folders, name: &str) -> Option<Object> {
    match load_theme(folders, name) {
        LoadedTheme::Read(file) => Some(file),
        _ => None,
    }
}

/// Loads a theme together with what it inherits.
fn load_theme(folders: &Folders, name: &str) -> LoadedTheme {
    let mut files = Vec::new();
    let mut next_name = Some(name.to_owned());
    let mut seen_names = Vec::new();
    while let Some(name) = next_name {
        if seen_names.contains(&name) {
            log::warn!("theme \"{name}\" inherits itself");
            return LoadedTheme::Broken;
        }
        let path =
            folders.theme_files(&name).into_iter().find(|path| theme::is_theme_name(&name) && path.is_file());
        let Some(path) = path else {
            if files.is_empty() {
                return LoadedTheme::Missing;
            }
            log::warn!("theme \"{}\": can't find what it inherits, \"{name}\"", seen_names.join("\" → \""));
            break;
        };
        let Some(file) = read_object(&path) else { return LoadedTheme::Broken };
        next_name = file
            .get("inherits")
            .and_then(|inherited| inherited.as_str())
            .filter(|inherited| !inherited.is_empty())
            .map(Into::into);
        seen_names.push(name);
        files.push(file);
    }
    LoadedTheme::Read(files.into_iter().rev().reduce(theme::merge_objects).unwrap_or_default())
}

/// Reads a file that comes with the bar, or a theme's file. If it can't be read, logs the reason and returns
/// None.
fn read_object(path: &Path) -> Option<Object> {
    let problem = match folders::read_file(path) {
        Ok(Some(text)) => match config::read_object(&text) {
            Ok(object) => return Some(object),
            Err(error) => format!("can't be read at line {}", error.line),
        },
        Ok(None) => "isn't there".into(),
        Err(e) => format!("can't be read: {e}"),
    };
    log::warn!("{}: {problem}", path.display());
    None
}
