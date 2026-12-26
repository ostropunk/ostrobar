//! Leaves the bar, popups and apps out of screenshots, recordings and screen sharing, as `"captures"` in config.json
//! says. The compositor is told which layers and windows should not be shown.

use ostrobar_compositor::{
    Command, Compositor, HidingWay, PRIVATE_LAYER_PREFIX, SHARED_SCREEN, escape_regex,
};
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

/// A pattern for the toolbars of wayscriber, which the user draws on the screen with. The drawing itself is in another layer.
const DRAWING_TOOLBAR_LAYERS: &str = "wayscriber-toolbar.*";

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
    /// Whether that plugin can also draw a screen on the virtual one.
    can_share_screen: Cell<bool>,
    /// The mode of each screen, by its name.
    screen_modes: RefCell<BTreeMap<String, String>>,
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
        self.can_share_screen.set(has_plugin && compositor.can_share_screen().unwrap_or_default());
        self.sent_rules.borrow_mut().clear();
    }

    pub fn has_plugin(&self) -> bool {
        self.has_plugin.get() == Some(true)
    }

    /// Whether the bar has tried to load the plugin, and it isn't there.
    pub fn is_plugin_missing(&self) -> bool {
        self.has_plugin.get() == Some(false)
    }

    pub fn can_share_screen(&self) -> bool {
        self.can_share_screen.get()
    }

    /// Tells the compositor what captures show. The groups are as in [`layer_rules`]. `is_forgotten` means that the
    /// compositor has forgotten what it was told. `file` gets the same rules, because the compositor loads it together with its
    /// config. Otherwise everything would be shown from when it has read its config until the bar has sent the rules again. A guest
    /// has no file, and it leaves the virtual screen to the desktop's own bar.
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
        let shared_screen = settings.shared_screen().filter(|_| file.is_some());
        let shared_mode = shared_screen.and_then(|screen| self.screen_modes.borrow().get(screen).cloned());
        commands.extend(shared_mode.iter().map(|mode| Command::PlaceSharedScreen { mode }));
        if let Some(file) = file {
            self.save_file(file, compositor.rules_file_text(&commands));
        }
        // Others should see the drawing and not the tools. Without the plugin, there would be a black box over the drawing.
        commands.push(Command::SetLayerCaptured(DRAWING_TOOLBAR_LAYERS, !self.has_plugin()));
        // Hyprland shows the user an error about a setting that no plugin has, so it isn't in the file.
        if self.has_plugin() {
            commands.push(Command::HideWhatHasNoRule(chosen_classes.is_some()));
        }
        if self.can_share_screen() && file.is_some() {
            commands.push(Command::ShowOnSharedScreen(shared_screen.unwrap_or_default()));
        }
        self.send_if_changed(compositor, &commands, is_forgotten);
        // The screen comes after its rules, so that it is in the right place from the start.
        if file.is_some() {
            self.create_or_remove_shared_screen(compositor, shared_mode.is_some());
        }
    }

    /// Without the plugin, the virtual screen is an ordinary one, where windows are shown whatever is hidden. If it is the only screen, the
    /// compositor moves all windows there. So it is only there while the plugin is and the real screen is connected.
    fn create_or_remove_shared_screen(&self, compositor: &dyn Compositor, is_wanted: bool) {
        // An earlier bar may have left the screen. It stays until the plugin has had time to load, so that a restart doesn't end a meeting.
        if self.has_plugin.get().is_none() {
            return;
        }
        let is_wanted = is_wanted && self.can_share_screen();
        let is_there = self.is_screen_connected(SHARED_SCREEN);
        let result = match (is_wanted, is_there) {
            (true, false) => compositor.create_shared_screen(),
            (false, true) => compositor.remove_shared_screen(),
            _ => return,
        };
        if let Err(e) = result {
            log::warn!("the screen to share can't be created or removed: {e}");
        }
        self.read_screens(compositor);
    }

    pub fn is_screen_connected(&self, name: &str) -> bool {
        self.screen_modes.borrow().contains_key(name)
    }

    /// Reads which screens there are. It is called when they have changed, because each question makes the bar wait for the compositor.
    pub fn read_screens(&self, compositor: &dyn Compositor) {
        match compositor.screen_modes() {
            Ok(screen_modes) => _ = self.screen_modes.replace(screen_modes),
            Err(e) => log::warn!("the screens aren't known: {e}"),
        }
    }

    fn send_if_changed(&self, compositor: &dyn Compositor, commands: &[Command], is_forgotten: bool) {
        let mut sent_rules = self.sent_rules.borrow_mut();
        if is_forgotten {
            sent_rules.clear();
        }
        // Everything is sent together, because each request makes the bar wait for the compositor.
        let rules = compositor.rules_file_text(commands);
        if *sent_rules == rules {
            return;
        }
        match compositor.send_rules(commands) {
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
