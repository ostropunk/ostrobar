//! Leaves the bar, popups and apps out of screenshots, recordings and screen sharing, as `"captures"` in config.json
//! says. The compositor is told which layers and windows should not be shown.

use ostrobar_compositor::{Command, Compositor, HidingWay, escape_regex, private_layers_pattern};
use ostrobar_core::captures::{CaptureSettings, Visibility};
use std::{cell::RefCell, collections::BTreeMap};

/// The names of the layers: `BAR_LAYER` for the bar with its cards, `POPUPS_LAYER` for the popups, `LARGE_TEXT_LAYER`
/// for a large text from a pill, and `INDICATOR_LAYER` for a level, such as the volume, that is shown for a moment. A group of popups has a name of its own that begins with `POPUPS_LAYER`.
pub const BAR_LAYER: &str = "ostrobar";
pub const POPUPS_LAYER: &str = "ostrobar-popups";
pub const LARGE_TEXT_LAYER: &str = "ostrobar-large";
pub const INDICATOR_LAYER: &str = "ostrobar-indicator";

pub fn popups_layer(group: &str) -> String {
    if group.is_empty() { POPUPS_LAYER.into() } else { format!("{POPUPS_LAYER}-{group}") }
}

/// Returns a pattern for the names of layers, and whether captures show the layers that it fits. `groups` are the groups
/// of popups that are on the screen: the group's name, its pill, and whether it says for itself that captures show it. If
/// two pills have a group with the same name, their popups are in the same layer. It is only shown if both may be.
fn layer_rules<'a>(
    settings: &CaptureSettings,
    groups: impl Iterator<Item = (&'a str, &'a str, Option<bool>)>,
) -> Vec<(String, bool)> {
    let mut shown_groups = BTreeMap::new();
    for (group, pill, own_choice) in groups {
        *shown_groups.entry(group).or_insert(true) &= settings.are_popups_shown(pill, own_choice);
    }
    // The rule for all popups comes before those for single groups, because the last rule that fits a layer is the one
    // that counts.
    let mut rules = vec![
        (BAR_LAYER.to_owned(), settings.is_bar_shown()),
        (LARGE_TEXT_LAYER.to_owned(), settings.is_bar_shown()),
        (INDICATOR_LAYER.to_owned(), settings.is_bar_shown()),
        (private_layers_pattern(), false),
        (format!("{POPUPS_LAYER}.*"), settings.are_all_popups_shown()),
    ];
    let group_rule = |(group, is_shown): (&str, bool)| (escape_regex(&popups_layer(group)), is_shown);
    rules.extend(shown_groups.into_iter().map(group_rule));
    rules
}

/// What the compositor has been told.
#[derive(Default)]
pub struct CaptureRules {
    /// The pattern for the layers, and whether captures show them.
    layers: RefCell<BTreeMap<String, bool>>,
    /// The settings that the rules for apps come from. None if none have been sent.
    apps: RefCell<Option<BTreeMap<String, Visibility>>>,
}

impl CaptureRules {
    /// Tells the compositor what captures show. The groups are as in [`layer_rules`]. `is_forgotten` means that the
    /// compositor has forgotten what it was told.
    pub fn update<'a>(
        &self,
        compositor: &dyn Compositor,
        settings: &CaptureSettings,
        groups: impl Iterator<Item = (&'a str, &'a str, Option<bool>)>,
        is_forgotten: bool,
    ) {
        let (mut sent_layers, mut sent_apps) = (self.layers.borrow_mut(), self.apps.borrow_mut());
        if is_forgotten {
            sent_layers.clear();
            *sent_apps = None;
        }
        for (layers, is_shown) in layer_rules(settings, groups) {
            // The first time, everything is sent, because a bar that ran before this one may have said
            // something else.
            if sent_layers.get(&layers) == Some(&is_shown) {
                continue;
            }
            match compositor.send(Command::SetLayerCaptured(&layers, is_shown)) {
                Ok(()) => _ = sent_layers.insert(layers, is_shown),
                Err(e) => log::warn!("captures may show \"{layers}\" or leave it out wrongly: {e}"),
            }
        }
        if sent_apps.as_ref() == Some(&settings.apps) {
            return;
        }
        let ways = [(HidingWay::LeftOut, Visibility::LeftOut), (HidingWay::BlackBox, Visibility::BlackBox)];
        let results = ways.map(|(way, visibility)| {
            let window_classes = settings.window_classes(visibility);
            compositor.send(Command::HideApps { way, window_classes: &window_classes })
        });
        match results.into_iter().collect::<Result<Vec<_>, _>>() {
            Ok(_) => *sent_apps = Some(settings.apps.clone()),
            Err(e) => log::warn!("captures may show apps that should be hidden: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules_for(captures: serde_json::Value, groups: &[(&str, &str, Option<bool>)]) -> Vec<(String, bool)> {
        let all_settings = [("captures".to_owned(), captures)].into_iter().collect();
        layer_rules(&CaptureSettings::new(&all_settings), groups.iter().copied())
    }

    #[test]
    fn a_private_pill_hides_the_bar_and_the_layer_of_its_popups() {
        let groups = [
            ("", "clock", None),
            ("", "mail", Some(true)),
            ("chat", "clock", None),
            ("own", "clock", Some(true)),
        ];
        let rules = rules_for(json!({ "pills": { "mail": "leftOut" } }), &groups);
        let expected = [
            ("ostrobar", false),
            ("ostrobar-large", false),
            ("ostrobar-indicator", false),
            ("ostrobar-private.*", false),
            ("ostrobar-popups.*", false),
            ("ostrobar\\-popups", false),
            ("ostrobar\\-popups\\-chat", false),
            ("ostrobar\\-popups\\-own", true),
        ];
        assert_eq!(rules, expected.map(|(layer, is_shown)| (layer.to_owned(), is_shown)));
    }

    /// A group that no longer decides for itself gets the user's choice again, and not what was sent for it before.
    #[test]
    fn every_group_has_a_rule() {
        let groups = [("a.(b", "clock", None)];
        let rules = rules_for(json!({ "popups": "leftOut" }), &groups);
        assert_eq!(
            rules[4..],
            [("ostrobar-popups.*".to_owned(), false), ("ostrobar\\-popups\\-a\\.\\(b".to_owned(), false)]
        );
    }
}
