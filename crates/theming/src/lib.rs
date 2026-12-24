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
pub mod order;
mod qt;
pub mod reach;
mod sddm;
mod wallpaper;
mod yazi;

use desk::{ChangeResult, Desk};
use order::Order;

/// An app that can follow the theme. Both functions get the order, or None if the app is left out. It then
/// gets its own colours back.
pub struct App {
    pub name: &'static str,
    /// Writes the app's files, and returns true if anything changed.
    pub update_files: fn(&Desk, Option<&Order>) -> ChangeResult,
    /// Tells the app about the change, if it is running.
    pub reload: fn(&Desk, Option<&Order>),
}

/// Themes every app that the order includes, and restores the others. Returns one line for each app that
/// changed or failed. An error in one app doesn't stop the others.
pub fn apply_theme(desk: &Desk, order: &Order) -> Vec<Result<String, String>> {
    let unknown = order.apps.keys().filter(|name| !apps::ALL.iter().any(|app| app.name == *name));
    let mut results: Vec<_> =
        unknown.map(|name| Err(format!("{name}: not an app the bar can theme"))).collect();
    for app in &apps::ALL {
        let is_themed = order.is_app_themed(app.name);
        // The wallpaper always gets the order, because the user can have a wallpaper of their own even when
        // it doesn't follow the theme.
        let app_order = (is_themed || app.name == "wallpaper").then_some(order);
        match (app.update_files)(desk, app_order) {
            Ok(false) => {}
            Ok(true) => {
                (app.reload)(desk, app_order);
                results.push(Ok(format!(
                    "{}: {}",
                    app.name,
                    if is_themed { &order.theme } else { "its own colours" }
                )));
            }
            Err(e) => results.push(Err(format!("{}: {e}", app.name))),
        }
    }
    results
}
