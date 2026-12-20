//! The other apps in the bar's theme (docs/reference/theme-apps.md).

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

use desk::{Desk, Done};
use order::Order;

/// An app that follows the theme. Both get the order, or none: the app is left out, and goes back to its own colours.
pub struct App {
    pub name: &'static str,
    /// Its files. True: something's another than it was.
    pub files: fn(&Desk, Option<&Order>) -> Done,
    /// The app that runs is told.
    pub tell: fn(&Desk, Option<&Order>),
}

/// Every app as the order says. What was done and what went wrong, a line each: one's trouble doesn't keep the
/// others from theirs.
pub fn apply(desk: &Desk, order: &Order) -> Vec<Result<String, String>> {
    let unknown = order.apps.keys().filter(|name| !apps::ALL.iter().any(|app| app.name == *name));
    let mut said: Vec<_> = unknown.map(|name| Err(format!("{name}: not an app the bar can theme"))).collect();
    for app in &apps::ALL {
        let follows = order.follows(app.name);
        // (the wallpaper has one of the user's without the theme too)
        let its = (follows || app.name == "wallpaper").then_some(order);
        match (app.files)(desk, its) {
            Ok(false) => {}
            Ok(true) => {
                (app.tell)(desk, its);
                said.push(Ok(format!(
                    "{}: {}",
                    app.name,
                    if follows { &order.theme } else { "its own colours" }
                )));
            }
            Err(e) => said.push(Err(format!("{}: {e}", app.name))),
        }
    }
    said
}
