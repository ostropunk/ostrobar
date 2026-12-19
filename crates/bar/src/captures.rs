//! What screenshots, recordings and screen sharing leave out of the bar (config.json's `"captures"`): the compositor is told
//! which of its layers they don't show.

use ostrobar_compositor::{Command, Compositor};
use ostrobar_core::setup::Setup;
use serde_json::Value as Json;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};

/// The bar with its cards; the popups, and a group of them.
pub const BAR: &str = "ostrobar-rs";
pub const POPUPS: &str = "ostrobar-rs-popups";

pub fn popups(group: &str) -> String {
    if group.is_empty() { POPUPS.into() } else { format!("{POPUPS}-{group}") }
}

/// What the compositor needs for it, beside the bar: that may take a minute.
pub fn ready(script: PathBuf) {
    std::thread::spawn(move || {
        if let Some(Err(e)) = ostrobar_compositor::current().map(|one| one.ready_captures(&script)) {
            log::warn!("the capture plugin: {e}");
        }
    });
}

/// What the compositor has been told: each layer, and whether captures show it.
#[derive(Default)]
pub struct Captures(RefCell<BTreeMap<String, bool>>);

impl Captures {
    /// `groups`: those of popups that say it themselves. `anew`: the compositor has forgotten what it was told.
    pub fn set<'a>(
        &self,
        compositor: &dyn Compositor,
        setup: &Setup,
        groups: impl Iterator<Item = (&'a str, bool)>,
        anew: bool,
    ) {
        let captures = setup.config.data().get("captures");
        let shown = |key: &str| captures.and_then(|c| c.get(key)) != Some(&Json::Bool(true));
        // (any group first, and then those of their own: the last that fits a layer holds)
        let mut now =
            vec![(BAR.to_owned(), shown("noBar")), (format!("{POPUPS}.*"), shown("noNotifications"))];
        now.extend(groups.map(|(group, shown)| (popups(group), shown)));
        let mut told = self.0.borrow_mut();
        if anew {
            told.clear();
        }
        for (layer, shown) in now {
            // (what it does by itself needs no rule)
            if told.get(&layer).copied().unwrap_or(true) == shown && !(anew && layer.starts_with(POPUPS)) {
                continue;
            }
            match compositor.send(Command::Captured(&layer, shown)) {
                Ok(()) => _ = told.insert(layer, shown),
                Err(e) => log::warn!("captures may show \"{layer}\" or leave it out wrongly: {e}"),
            }
        }
    }
}
