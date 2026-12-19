//! The installed apps that can have the bar's theme, each on or off, with what one still needs to read it.

use crate::{
    Got,
    parts::{button, column, faint, line, toggle},
};
use ostrobar_pill::{Words, parts::small};
use ostrobar_protocol::node::Node;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct App {
    app: String,
    /// A program's own name; "" for what has one in the user's language.
    title: String,
    needs: Option<Needs>,
}

/// A line for a file, or without one a command.
#[derive(Debug, Deserialize)]
struct Needs {
    file: String,
    line: String,
}

/// What isn't a program of its own, with its name's key.
const NAMED: [(&str, &str); 8] = [
    ("gtk", "gtk_apps"),
    ("qt", "qt_and_kde_apps"),
    ("hyprland", "hyprland_s_borders"),
    ("hyprtoolkit", "hyprtoolkit_title"),
    ("hyprlock", "the_lock_screen_hyprlock"),
    ("wallpaper", "the_wallpaper_hyprpaper"),
    ("cursor", "pointer"),
    ("sddm", "the_login_screen_sddm"),
];

impl App {
    fn title(&self, words: &Words) -> String {
        let key = NAMED.iter().find(|(app, _)| *app == self.app).map(|(_, key)| words.t(key, &[]));
        key.map_or_else(
            || if self.title.is_empty() { self.app.clone() } else { self.title.clone() },
            |name| crate::parts::capital(&name),
        )
    }
}

/// What the app needs, to copy.
pub fn line_of<'a>(all: &'a [App], app: &str) -> Option<&'a str> {
    all.iter().find(|one| one.app == app)?.needs.as_ref().map(|needs| needs.line.as_str())
}

/// `copied`: the app whose line was, just now.
pub fn page(all: &[App], got: &Got, words: &Words, copied: Option<&str>) -> Node {
    let t = |key: &str| words.t(key, &[]);
    let mut parts = vec![faint(t("they_take_the_bar_s_colours"))];
    parts.extend(all.iter().map(|app| {
        let title = app.title(words);
        let on = got.follows(&app.app);
        let mut its = vec![toggle(title.clone(), on, &format!("set:themeApps.{}", app.app))];
        if let Some(needs) = app.needs.as_ref().filter(|_| on) {
            its.push(faint(if needs.file.is_empty() {
                t("run_once_in_a_terminal")
            } else {
                words.t("add_to_file", &[("file", needs.file.as_str().into())])
            }));
            let action = format!("copy:{}", app.app);
            let icon = if copied == Some(app.app.as_str()) { "check" } else { "clipboard" };
            let copy = button("", icon, &action).spoken(format!("{title}: {}", t("copy"))).id(action);
            its.push(line(1.0, vec![small(needs.line.clone(), "textSoft").grow(), copy]));
        }
        column(0.5, its).id(format!("app {}", app.app))
    }));
    parts.push(faint(t("which_file_each_one_gets_docs")));
    column(1.5, parts)
}
