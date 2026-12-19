//! The other apps in the bar's theme (docs/reference/theme-apps.md).

pub mod apps;
mod chromium;
pub mod desk;
mod fastfetch;
mod gtk;
mod hyprlock;
mod logo;
mod mozilla;
pub mod order;
mod qt;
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
        let its = order.follows(app.name).then_some(order);
        match (app.files)(desk, its) {
            Ok(false) => {}
            Ok(true) => {
                (app.tell)(desk, its);
                said.push(Ok(format!(
                    "{}: {}",
                    app.name,
                    its.map_or("its own colours", |order| &order.theme)
                )));
            }
            Err(e) => said.push(Err(format!("{}: {e}", app.name))),
        }
    }
    said
}
