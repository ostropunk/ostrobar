//! The page with the installed apps that can follow the bar's theme. Each can be turned on or off, and the
//! page shows what an app still needs to read the theme.

use crate::{
    BarState,
    elements::{column, copy_button, help_text, line, toggle},
};
use ostrobar_pill::{Texts, elements::small_wrapped_text};
use ostrobar_protocol::node::Node;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ThemedApp {
    app: String,
    /// The program's own name. It is empty for the entries in `TRANSLATED_NAMES`, whose names are translated.
    title: String,
    needs: Option<MissingLine>,
}

/// What the user has to do for the app: add `line` to `file`, or run `line` as a command if `file` is empty.
#[derive(Debug, Deserialize)]
struct MissingLine {
    file: String,
    line: String,
}

/// The entries that aren't a single program, each with the key of its name in the language files.
const TRANSLATED_NAMES: [(&str, &str); 8] = [
    ("gtk", "gtk_apps"),
    ("qt", "qt_and_kde_apps"),
    ("hyprland", "hyprland_s_borders"),
    ("hyprtoolkit", "hyprtoolkit_title"),
    ("hyprlock", "the_lock_screen_hyprlock"),
    ("wallpaper", "the_wallpaper_hyprpaper"),
    ("cursor", "cursor"),
    ("sddm", "the_login_screen_sddm"),
];

impl ThemedApp {
    fn display_title(&self, texts: &Texts) -> String {
        let key = TRANSLATED_NAMES.iter().find(|(app, _)| *app == self.app).map(|(_, key)| texts.t(key, &[]));
        key.map_or_else(
            || if self.title.is_empty() { self.app.clone() } else { self.title.clone() },
            |name| crate::elements::capitalize(&name),
        )
    }
}

/// Returns the line that the app needs, for the clipboard.
pub fn missing_line<'a>(apps: &'a [ThemedApp], app: &str) -> Option<&'a str> {
    apps.iter().find(|candidate| candidate.app == app)?.needs.as_ref().map(|needs| needs.line.as_str())
}

/// Builds the page. `copied_app` is the app whose line has just been copied.
pub fn page(apps: &[ThemedApp], bar_state: &BarState, texts: &Texts, copied_app: Option<&str>) -> Node {
    let t = |key: &str| texts.t(key, &[]);
    let mut parts = vec![help_text(t("they_take_the_bar_s_colours"))];
    parts.extend(apps.iter().map(|app| {
        let title = app.display_title(texts);
        let is_on = bar_state.is_app_themed(&app.app);
        let mut nodes = vec![toggle(title.clone(), is_on, &format!("set:themeApps.{}", app.app))];
        if let Some(needs) = app.needs.as_ref().filter(|_| is_on) {
            nodes.push(help_text(if needs.file.is_empty() {
                t("run_once_in_a_terminal")
            } else {
                texts.t("add_to_file", &[("file", needs.file.as_str().into())])
            }));
            let action = format!("copy:{}", app.app);
            let line_copy_button =
                copy_button(texts, Some(&title), copied_app == Some(app.app.as_str()), &action);
            nodes.push(line(
                1.0,
                vec![small_wrapped_text(needs.line.clone(), "textSoft").grow(), line_copy_button],
            ));
        }
        column(0.5, nodes).id(format!("app {}", app.app))
    }));
    parts.push(help_text(t("which_file_each_one_gets_docs")));
    column(1.5, parts)
}
