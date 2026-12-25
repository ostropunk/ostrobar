//! Leaves the bar, popups and apps out of screenshots, recordings and screen sharing, as `"captures"` in config.json
//! says. The compositor is told which layers and windows should not be shown.

use ostrobar_compositor::{Command, Compositor, HidingWay, PRIVATE_LAYER_PREFIX, escape_regex};
use ostrobar_core::{
    captures::{CaptureSettings, Visibility},
    files,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::Path,
};

/// The names of the layers: `BAR_LAYER` for the bar with its cards, `POPUPS_LAYER` for the popups, `LARGE_TEXT_LAYER`
/// for a large text from a pill, and `INDICATOR_LAYER` for a level, such as the volume, that is shown for a moment. A group of popups has a name of its own that begins with `POPUPS_LAYER`.
/// `BAR_COPY_LAYER` is the copy of the bar that captures show when the bar itself is hidden.
pub const BAR_LAYER: &str = "ostrobar";
pub const BAR_COPY_LAYER: &str = "ostrobar-copy";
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
        // Programs such as the prompter hide these themselves, but only the bar's file is loaded with the compositor's config.
        (format!("{PRIVATE_LAYER_PREFIX}.*"), false),
        (format!("{POPUPS_LAYER}.*"), settings.are_all_popups_shown()),
    ];
    let group_rule = |(group, is_shown): (&str, bool)| (escape_regex(&popups_layer(group)), is_shown);
    rules.extend(shown_groups.into_iter().map(group_rule));
    rules
}

/// What the compositor has been told.
#[derive(Default)]
pub struct CaptureRules {
    /// The rules as text, or empty if the compositor hasn't been told anything.
    sent_rules: RefCell<String>,
    /// Whether the compositor has the capture plugin. None until the bar has tried to load it.
    has_plugin: Cell<Option<bool>>,
    /// The text of the file with the rules.
    file_text: RefCell<String>,
}

impl CaptureRules {
    /// Asks the compositor whether it has the capture plugin. It is called when the bar has tried to load the plugin, and when
    /// the plugin has come or gone. Afterwards the rules have to be updated, because a new plugin hasn't been told anything.
    pub fn check_plugin(&self, compositor: &dyn Compositor) {
        let has_plugin = compositor.has_capture_plugin().unwrap_or_else(|e| {
            log::warn!("the capture plugin isn't found: {e}");
            false
        });
        self.has_plugin.set(Some(has_plugin));
        self.sent_rules.borrow_mut().clear();
    }

    pub fn has_plugin(&self) -> bool {
        self.has_plugin.get() == Some(true)
    }

    /// Whether the bar has tried to load the plugin, and it isn't there.
    pub fn is_plugin_missing(&self) -> bool {
        self.has_plugin.get() == Some(false)
    }

    /// Tells the compositor what captures show. The groups are as in [`layer_rules`]. `is_forgotten` means that the
    /// compositor has forgotten what it was told. `file` gets the same rules, because the compositor loads it together with its
    /// config. Otherwise everything would be shown from when it has read its config until the bar has sent the rules again.
    pub fn update<'a>(
        &self,
        compositor: &dyn Compositor,
        settings: &CaptureSettings,
        groups: impl Iterator<Item = (&'a str, &'a str, Option<bool>)>,
        file: Option<&Path>,
        is_forgotten: bool,
    ) {
        let layer_rules = layer_rules(settings, groups);
        let layer_commands =
            layer_rules.iter().map(|(layers, is_shown)| Command::SetLayerCaptured(layers, *is_shown));
        let left_out_classes = settings.window_classes(Visibility::LeftOut);
        let black_box_classes = settings.window_classes(Visibility::BlackBox);
        let chosen_classes = settings.chosen_window_classes();
        let app_commands = [
            Command::HideApps { way: HidingWay::LeftOut, window_classes: &left_out_classes },
            Command::HideApps { way: HidingWay::BlackBox, window_classes: &black_box_classes },
            Command::ShowOnlyApps(chosen_classes.as_ref()),
        ];
        let mut commands: Vec<_> = layer_commands.chain(app_commands).collect();
        commands.push(Command::PutLayerUnderOthers(BAR_COPY_LAYER));
        if let Some(file) = file {
            self.save_file(file, compositor.rules_file_text(&commands));
        }
        // Hyprland shows the user an error about a setting that no plugin has, so it isn't in the file.
        if self.has_plugin() {
            commands.push(Command::HideWhatHasNoRule(chosen_classes.is_some()));
        }
        let mut sent_rules = self.sent_rules.borrow_mut();
        if is_forgotten {
            sent_rules.clear();
        }
        // Everything is sent together, because each request makes the bar wait for the compositor.
        let rules = compositor.rules_file_text(&commands);
        if *sent_rules == rules {
            return;
        }
        match compositor.send_rules(&commands) {
            Ok(()) => *sent_rules = rules,
            Err(e) => log::warn!("captures may show what should be hidden: {e}"),
        }
    }

    fn save_file(&self, file: &Path, text: String) {
        let mut saved_text = self.file_text.borrow_mut();
        if *saved_text == text {
            return;
        }
        match files::save(file, &text) {
            Ok(()) => *saved_text = text,
            Err(e) => log::warn!(
                "captures can show what is hidden for a moment when the compositor reads its config: {}: {e}",
                file.display()
            ),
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
