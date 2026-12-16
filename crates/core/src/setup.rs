//! Config, theme and language together, read from their files.

use crate::{
    Object,
    config::{self, Config, Source, Texts},
    folders::{self, Folders},
    keys::Keys,
    language::{self, Language},
    problem::Problem,
    text,
    theme::{self, Theme},
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Setup {
    pub config: Config,
    pub theme: Theme,
    pub language: Language,
    pub keys: Keys,
    /// What's wrong with the files, for the ⚠ box.
    pub problems: Vec<Problem>,
    pub folders: Folders,
    /// The last texts that could be read, for when one can't be for a moment.
    texts: [String; 3],
    /// The theme's and the languages' files as they last read well.
    theme_file: Object,
    language_file: Object,
    english: Object,
}

impl Setup {
    pub fn read(folders: Folders) -> Self {
        let config = Config::new(&folders.default_config(), &folders.user_config());
        let mut setup = Self {
            theme: Theme::new("", &Object::new(), &config),
            config,
            language: Language::default(),
            keys: Keys::default(),
            problems: Vec::new(),
            folders,
            texts: Default::default(),
            theme_file: Object::new(),
            language_file: Object::new(),
            english: Object::new(),
        };
        setup.again();
        setup
    }

    /// Read everything again. What can't be read now stays as it was.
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

    fn read_keys(&mut self) {
        let path = self.folders.user_keys();
        let preset = object(&self.folders.preset_keys(self.config.is_on("keyboardVim"))).unwrap_or_default();
        match folders::read(&path) {
            Ok(yours) => self.keys.read(&yours.unwrap_or_default(), &preset, &path),
            Err(e) => log::warn!("{}: can't be read: {e}", path.display()),
        }
        self.problems.extend(self.keys.problems.iter().cloned());
    }

    /// The user's config as it is, when it's worth keeping for a start with a broken one: it reads, and
    /// isn't the one that's kept.
    pub fn to_keep(&self) -> Option<&str> {
        let [_, yours, last_good] = &self.texts;
        let good = self.config.source() == Source::Yours && !self.config.is_stale();
        (good && yours != last_good).then_some(yours)
    }

    /// The files it was read from, there or not: what to watch.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files = vec![
            self.folders.default_config(),
            self.folders.user_config(),
            self.folders.language("en"),
            self.folders.user_keys(),
            self.folders.user_keys(),
        ];
        files.push(self.folders.language(&self.language.code));
        // a theme, and all it inherits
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
        let want = self.config.text("language").to_owned();
        let path = self.folders.language(&want);
        if language::is_code(&want) && path.is_file() {
            // (there, but broken: as it was, or in English)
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
        let want = self.config.text("theme").to_owned();
        let mut name = want.clone();
        match load(&self.folders, &want) {
            Loaded::Read(file) => self.theme_file = file,
            // (there, but broken: as it was, if it's the one that's on)
            Loaded::Broken if self.theme.name == want => {}
            found => {
                if matches!(found, Loaded::Missing) {
                    self.missing("problem.no_theme", "theme", &want);
                }
                // the one that's on stays; at start, the one the bar comes with
                name.clone_from(&self.theme.name);
                if name.is_empty() {
                    name = self.config.default_text("theme").into();
                    if let Loaded::Read(file) = load(&self.folders, &name) {
                        self.theme_file = file;
                    }
                }
            }
        }
        self.theme = Theme::new(&name, &self.theme_file, &self.config);
    }

    /// Something the config names that there's no file for.
    fn missing(&mut self, key: &'static str, setting: &'static str, name: &str) {
        let line = text::line_of(&self.texts[1], setting);
        self.problems.push(Problem {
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
    /// There, but it (or what it inherits) can't be read; it's logged.
    Broken,
}

/// A theme with what it inherits.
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

/// A file that comes with the bar, or a theme; none (and logged) when it can't be read.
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
