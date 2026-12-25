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
    pub generic_name: String,
    pub comment: String,
    keywords: Vec<String>,
    command: String,
    needs_terminal: bool,
    file: PathBuf,
}

/// Returns all the apps that should be shown in menus, sorted by name.
pub fn installed_apps() -> Vec<App> {
    let to_text = |text: Option<glib::GString>| text.map(String::from).unwrap_or_default();
    let read_app = |entry: gio::AppInfo| {
        let entry: DesktopAppInfo = entry.downcast().ok()?;
        entry.should_show().then(|| App {
            id: to_text(entry.id()).trim_end_matches(".desktop").into(),
            name: entry.name().into(),
            generic_name: to_text(entry.generic_name()),
            comment: to_text(entry.description()),
            keywords: entry.keywords().into_iter().map(|word| word.to_lowercase()).collect(),
            command: entry
                .commandline()
                .map(|command| command.to_string_lossy().into_owned())
                .unwrap_or_default(),
            needs_terminal: entry.boolean("Terminal"),
            file: entry.filename().unwrap_or_default(),
        })
    };
    let mut apps: Vec<App> = gio::AppInfo::all().into_iter().filter_map(read_app).collect();
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// Returns the apps that match, with the best match first. If nothing is typed, it returns all of them, with
/// the most used first.
pub fn find_matches<'a>(
    apps: &'a [App],
    typed_text: &str,
    launch_counts: &BTreeMap<String, u32>,
) -> Vec<&'a App> {
    let typed_text = typed_text.trim().to_lowercase();
    let start_count = |app: &App| launch_counts.get(&app.id).copied().unwrap_or_default();
    let mut scored_apps: Vec<(u32, &App)> = if typed_text.is_empty() {
        apps.iter().map(|app| (start_count(app), app)).collect()
    } else {
        let matches = apps.iter().filter_map(|app| Some((app.match_score(&typed_text)?, app)));
        matches.map(|(score, app)| (score + (start_count(app) * 2).min(30), app)).collect()
    };
    // The apps are already sorted by name, and those with the same score stay in that order.
    scored_apps.sort_by_key(|(score, _)| Reverse(*score));
    scored_apps.into_iter().map(|(_, app)| app).collect()
}

impl App {
    fn match_score(&self, typed_text: &str) -> Option<u32> {
        let name = self.name.to_lowercase();
        let is_separator = |c: char| c.is_whitespace() || "-_.".contains(c);
        Some(if name == typed_text {
            120
        } else if name.starts_with(typed_text) {
            100
        } else if name.split(is_separator).any(|word| word.starts_with(typed_text)) {
            80
        } else if name.contains(typed_text) {
            60
        } else if self.generic_name.to_lowercase().contains(typed_text) {
            45
        } else if self.keywords.iter().any(|word| word.starts_with(typed_text)) {
            40
        } else if self.command.to_lowercase().contains(typed_text) {
            25
        } else {
            // The letters appear in the name in the same order, so "lbo" finds LibreOffice.
            let mut letters = name.chars();
            typed_text.chars().all(|letter| letters.any(|name_letter| name_letter == letter)).then_some(10)?
        })
    }

    pub fn start(&self) {
        if !self.needs_terminal {
            return launch(&["gio", "launch", &self.file.to_string_lossy()]);
        }
        match glib::shell_parse_argv(&self.command) {
            Ok(arguments) => {
                let arguments: Vec<_> = arguments.iter().map(|argument| argument.to_string_lossy()).collect();
                // Leave out codes such as `%f`, which stand for files to open. There are none here.
                let is_code =
                    |argument: &str| argument.len() == 2 && argument.starts_with('%') && argument != "%%";
                let arguments: Vec<_> =
                    arguments.iter().map(AsRef::as_ref).filter(|argument| !is_code(argument)).collect();
                launch_in_terminal(&arguments, &TerminalWindow::default());
            }
            Err(e) => eprintln!("{}: its command can't be read: {e}", self.file.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app(name: &str, generic_name: &str, command: &str) -> App {
        let to_text = |text: &str| text.to_owned();
        App {
            id: name.to_lowercase(),
            name: to_text(name),
            generic_name: to_text(generic_name),
            command: to_text(command),
            keywords: vec![format!("{}x", command)],
            ..App::default()
        }
    }

    #[test]
    fn best_match_first_and_then_the_most_started() {
        let apps = [
            new_app("Files", "File manager", "nautilus"),
            new_app("Firefox", "Web browser", "firefox"),
            new_app("LibreOffice", "Office", "soffice"),
            new_app("Web", "", "epiphany"),
        ];
        let mut start_counts = BTreeMap::new();
        let find_names = |typed_text: &str, start_counts: &_| {
            find_matches(&apps, typed_text, start_counts)
                .iter()
                .map(|app| app.name.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(find_names("fi", &start_counts), "Files Firefox LibreOffice");
        assert_eq!(find_names("web", &start_counts), "Web Firefox");
        assert_eq!(find_names("lbo", &start_counts), "LibreOffice");
        assert_eq!(find_names("epiphany", &start_counts), "Web");
        assert_eq!(find_names("zzz", &start_counts), "");
        start_counts.insert("firefox".into(), 3);
        assert_eq!(find_names("", &start_counts), "Firefox Files LibreOffice Web");
        assert_eq!(find_names("fi", &start_counts), "Firefox Files LibreOffice");
    }
}
