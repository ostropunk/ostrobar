//! Leaves parts of the bar out of screenshots, recordings and screen sharing, as `"captures"` in config.json
//! says. The compositor is told which of the bar's layers should not be shown.

use ostrobar_compositor::{Command, Compositor};
use ostrobar_core::loaded_settings::LoadedSettings;
use serde_json::Value as Json;
use std::{cell::RefCell, collections::BTreeMap};

/// The names of the layers: `BAR_LAYER` for the bar with its cards, `POPUPS_LAYER` for the popups. A group of popups has
/// a name of its own that begins with `POPUPS_LAYER`.
pub const BAR_LAYER: &str = "ostrobar";
pub const POPUPS_LAYER: &str = "ostrobar-popups";

pub fn popups_layer(group: &str) -> String {
    if group.is_empty() { POPUPS_LAYER.into() } else { format!("{POPUPS_LAYER}-{group}") }
}

/// What the compositor has been told: each layer, and whether captures show it.
#[derive(Default)]
pub struct CaptureRules(RefCell<BTreeMap<String, bool>>);

impl CaptureRules {
    /// Tells the compositor what captures show. `groups` are the groups of popups that decide this for
    /// themselves. `is_forgotten` means that the compositor has forgotten what it was told.
    pub fn update<'a>(
        &self,
        compositor: &dyn Compositor,
        loaded_settings: &LoadedSettings,
        groups: impl Iterator<Item = (&'a str, bool)>,
        is_forgotten: bool,
    ) {
        let captures = loaded_settings.config.all_settings().get("captures");
        let is_shown = |key: &str| captures.and_then(|c| c.get(key)) != Some(&Json::Bool(true));
        // The rule for all popups comes before those for single groups, because the last rule that fits a
        // layer is the one that counts.
        let mut rules = vec![
            (BAR_LAYER.to_owned(), is_shown("noBar")),
            (format!("{POPUPS_LAYER}.*"), is_shown("noPopups")),
        ];
        rules.extend(groups.map(|(group, is_shown)| (popups_layer(group), is_shown)));
        let mut sent_rules = self.0.borrow_mut();
        if is_forgotten {
            sent_rules.clear();
        }
        for (layer, is_shown) in rules {
            // The first time, everything is sent, because a bar that ran before this one may have said
            // something else.
            if sent_rules.get(&layer) == Some(&is_shown) {
                continue;
            }
            match compositor.send(Command::SetLayerCaptured(&layer, is_shown)) {
                Ok(()) => _ = sent_rules.insert(layer, is_shown),
                Err(e) => log::warn!("captures may show \"{layer}\" or leave it out wrongly: {e}"),
            }
        }
    }
}
