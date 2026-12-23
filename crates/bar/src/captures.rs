//! Leaves parts of the bar out of screenshots, recordings and screen sharing, as `"captures"` in config.json
//! says. The compositor is told which of the bar's layers should not be shown.

use ostrobar_compositor::{Command, Compositor};
use ostrobar_core::setup::Setup;
use serde_json::Value as Json;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};

/// The names of the layers: `BAR` for the bar with its cards, `POPUPS` for the popups. A group of popups has
/// a name of its own that begins with `POPUPS`.
pub const BAR: &str = "ostrobar";
pub const POPUPS: &str = "ostrobar-popups";

pub fn popups(group: &str) -> String {
    if group.is_empty() { POPUPS.into() } else { format!("{POPUPS}-{group}") }
}

/// Gets the compositor ready to leave layers out, in a thread because it can take a minute.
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
    /// Tells the compositor what captures show. `groups` are the groups of popups that decide this for
    /// themselves. `anew` means that the compositor has forgotten what it was told.
    pub fn set<'a>(
        &self,
        compositor: &dyn Compositor,
        setup: &Setup,
        groups: impl Iterator<Item = (&'a str, bool)>,
        anew: bool,
    ) {
        let captures = setup.config.data().get("captures");
        let shown = |key: &str| captures.and_then(|c| c.get(key)) != Some(&Json::Bool(true));
        // The rule for all popups comes before those for single groups, because the last rule that fits a
        // layer is the one that counts.
        let mut now =
            vec![(BAR.to_owned(), shown("noBar")), (format!("{POPUPS}.*"), shown("noNotifications"))];
        now.extend(groups.map(|(group, shown)| (popups(group), shown)));
        let mut told = self.0.borrow_mut();
        if anew {
            told.clear();
        }
        for (layer, shown) in now {
            // The first time, everything is sent, because a bar that ran before this one may have said
            // something else.
            if told.get(&layer) == Some(&shown) {
                continue;
            }
            match compositor.send(Command::Captured(&layer, shown)) {
                Ok(()) => _ = told.insert(layer, shown),
                Err(e) => log::warn!("captures may show \"{layer}\" or leave it out wrongly: {e}"),
            }
        }
    }
}
