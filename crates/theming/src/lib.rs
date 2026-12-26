//! Gives other apps the same theme as the bar, see docs/reference/theme-apps.md.

pub mod apps;
mod chromium;
mod cursor;
pub mod desk;
mod fastfetch;
pub mod fetch;
mod gtk;
mod hyprlock;
mod logo;
mod mozilla;
mod qt;
pub mod reach;
mod sddm;
pub mod theme_request;
mod wallpaper;
mod yazi;

use desk::{ChangeResult, Desk};
use theme_request::ThemeRequest;

/// An app that can follow the theme. Both functions get the request, or None if the app is left out. It then
/// gets its own colours back.
pub struct App {
    pub name: &'static str,
    /// Writes the app's files, and returns true if anything changed.
    pub update_files: fn(&Desk, Option<&ThemeRequest>) -> ChangeResult,
    /// Tells the app about the change, if it is running.
    pub reload: fn(&Desk, Option<&ThemeRequest>),
}

/// Returns the result of an app's `update_files` when there may be problems to report, though the rest was done. The app
/// is only told by [`apply_theme`] if there are none, so otherwise `reload` tells it here.
fn result_with_problems(has_changed: bool, problems: &[String], reload: impl FnOnce()) -> ChangeResult {
    if problems.is_empty() {
        return Ok(has_changed);
    }
    if has_changed {
        reload();
    }
    Err(problems.join("; "))
}

/// Themes every app that the request includes, and restores the others. Returns one line for each app that
/// changed or failed. An error in one app doesn't stop the others.
pub fn apply_theme(desk: &Desk, theme_request: &ThemeRequest) -> Vec<Result<String, String>> {
    let unknown = theme_request.apps.keys().filter(|name| !apps::ALL.iter().any(|app| app.name == *name));
    let mut results: Vec<_> =
        unknown.map(|name| Err(format!("{name}: not an app the bar can theme"))).collect();
    for app in &apps::ALL {
        let is_themed = theme_request.is_app_themed(app.name);
        // The wallpaper always gets the request, because the user can have a wallpaper of their own even when
        // it doesn't follow the theme.
        let app_order = (is_themed || app.name == "wallpaper").then_some(theme_request);
        match (app.update_files)(desk, app_order) {
            Ok(false) => {}
            Ok(true) => {
                (app.reload)(desk, app_order);
                results.push(Ok(format!(
                    "{}: {}",
                    app.name,
                    if is_themed { &theme_request.theme } else { "its own colours" }
                )));
            }
            Err(e) => results.push(Err(format!("{}: {e}", app.name))),
        }
    }
    results
}
