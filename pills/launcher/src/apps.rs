//! The apps on the computer. This finds the ones that match what the user types, and starts them.

use gio::{glib, prelude::*};
use gio_unix::DesktopAppInfo;
use ostrobar_pill::{TerminalWindow, launch, launch_in_terminal};
use std::{cmp::Reverse, collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct App {
    /// The name of the app's desktop file, without ".desktop".
    pub id: String,
    pub name: String,
    pub generic: String,
    pub comment: String,
    keywords: Vec<String>,
    command: String,
    terminal: bool,
    file: PathBuf,
}

/// Returns all the apps that should be shown in menus, sorted by name.
pub fn all() -> Vec<App> {
    let text = |text: Option<glib::GString>| text.map(String::from).unwrap_or_default();
    let one = |entry: gio::AppInfo| {
        let entry: DesktopAppInfo = entry.downcast().ok()?;
        entry.should_show().then(|| App {
            id: text(entry.id()).trim_end_matches(".desktop").into(),
            name: entry.name().into(),
            generic: text(entry.generic_name()),
            comment: text(entry.description()),
            keywords: entry.keywords().into_iter().map(|word| word.to_lowercase()).collect(),
            command: entry.commandline().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default(),
            terminal: entry.boolean("Terminal"),
            file: entry.filename().unwrap_or_default(),
        })
    };
    let mut all: Vec<App> = gio::AppInfo::all().into_iter().filter_map(one).collect();
    all.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    all.dedup_by(|a, b| a.id == b.id);
    all
}

/// Returns the apps that match, with the best match first. If nothing is typed, it returns all of them, with
/// the most used first.
pub fn find<'a>(all: &'a [App], typed: &str, started: &BTreeMap<String, u32>) -> Vec<&'a App> {
    let typed = typed.trim().to_lowercase();
    let times = |app: &App| started.get(&app.id).copied().unwrap_or_default();
    let mut found: Vec<(u32, &App)> = if typed.is_empty() {
        all.iter().map(|app| (times(app), app)).collect()
    } else {
        let fits = all.iter().filter_map(|app| Some((app.fits(&typed)?, app)));
        fits.map(|(fits, app)| (fits + (times(app) * 2).min(30), app)).collect()
    };
    // The apps are already sorted by name, and those with the same score stay in that order.
    found.sort_by_key(|(score, _)| Reverse(*score));
    found.into_iter().map(|(_, app)| app).collect()
}

impl App {
    fn fits(&self, typed: &str) -> Option<u32> {
        let name = self.name.to_lowercase();
        let between = |c: char| c.is_whitespace() || "-_.".contains(c);
        Some(if name == typed {
            120
        } else if name.starts_with(typed) {
            100
        } else if name.split(between).any(|word| word.starts_with(typed)) {
            80
        } else if name.contains(typed) {
            60
        } else if self.generic.to_lowercase().contains(typed) {
            45
        } else if self.keywords.iter().any(|word| word.starts_with(typed)) {
            40
        } else if self.command.to_lowercase().contains(typed) {
            25
        } else {
            // The letters appear in the name in the same order, so "lbo" finds LibreOffice.
            let mut name = name.chars();
            typed.chars().all(|letter| name.any(|c| c == letter)).then_some(10)?
        })
    }

    pub fn start(&self) {
        if !self.terminal {
            return launch(&["gio", "launch", &self.file.to_string_lossy()]);
        }
        match glib::shell_parse_argv(&self.command) {
            Ok(words) => {
                let words: Vec<_> = words.iter().map(|word| word.to_string_lossy()).collect();
                // Leave out codes such as `%f`, which stand for files to open. There are none here.
                let is_code = |word: &str| word.len() == 2 && word.starts_with('%') && word != "%%";
                let words: Vec<_> = words.iter().map(AsRef::as_ref).filter(|word| !is_code(word)).collect();
                launch_in_terminal(&words, &TerminalWindow::default());
            }
            Err(e) => eprintln!("{}: its command can't be read: {e}", self.file.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, generic: &str, command: &str) -> App {
        let text = |text: &str| text.to_owned();
        App {
            id: name.to_lowercase(),
            name: text(name),
            generic: text(generic),
            command: text(command),
            keywords: vec![format!("{}x", command)],
            ..App::default()
        }
    }

    #[test]
    fn the_best_fit_first_and_those_started_most() {
        let all = [
            app("Files", "File manager", "nautilus"),
            app("Firefox", "Web browser", "firefox"),
            app("LibreOffice", "Office", "soffice"),
            app("Web", "", "epiphany"),
        ];
        let mut started = BTreeMap::new();
        let find = |typed: &str, started: &_| {
            find(&all, typed, started).iter().map(|app| app.name.clone()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(find("fi", &started), "Files Firefox LibreOffice");
        assert_eq!(find("web", &started), "Web Firefox");
        assert_eq!(find("lbo", &started), "LibreOffice");
        assert_eq!(find("epiphany", &started), "Web");
        assert_eq!(find("zzz", &started), "");
        started.insert("firefox".into(), 3);
        assert_eq!(find("", &started), "Firefox Files LibreOffice Web");
        assert_eq!(find("fi", &started), "Firefox Files LibreOffice");
    }
}
