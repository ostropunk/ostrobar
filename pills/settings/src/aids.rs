//! The accessibility aids that are only settings, so that a switch on the page can turn them on and off:
//! large text, high contrast and less motion. Each switch changes the bar and the setting that other apps
//! read, which is GNOME's. The other aids need packages, or lines in `hyprland.lua`, so `ostrobar setup` sets
//! them up. The set-up can turn on these three as well, and uses the same values.

use crate::BarState;
use ostrobar_pill::{file, output_of};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, path::PathBuf};

/// The size of large text in percent.
const LARGE_TEXT_PERCENT: f64 = 125.0;
/// The names of the high-contrast themes begin with this.
const HIGH_CONTRAST_PREFIX: &str = "highcontrast/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aid {
    LargeText,
    HighContrast,
    LessMotion,
}

impl Aid {
    /// Every aid with its name, which is the same as in the set-up.
    pub const ALL: [(Self, &str); 3] = [
        (Self::LargeText, "largeText"),
        (Self::HighContrast, "highContrast"),
        (Self::LessMotion, "reduceMotion"),
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, aid_name)| *aid_name == name).map(|(aid, _)| *aid)
    }

    pub fn is_on(self, bar_state: &BarState) -> bool {
        match self {
            Self::LargeText => scale_setting(bar_state)
                .and_then(Json::as_f64)
                .is_some_and(|scale| scale >= LARGE_TEXT_PERCENT),
            Self::HighContrast => bar_state.text_setting("theme").starts_with(HIGH_CONTRAST_PREFIX),
            Self::LessMotion => bar_state.is_setting_on("reduceMotion"),
        }
    }

    /// Returns GNOME's setting for the aid, as its schema, its key and the value that turns the aid on.
    fn gnome_setting(self) -> [&'static str; 3] {
        match self {
            Self::LargeText => ["org.gnome.desktop.interface", "text-scaling-factor", "1.25"],
            Self::HighContrast => ["org.gnome.desktop.a11y.interface", "high-contrast", "true"],
            Self::LessMotion => ["org.gnome.desktop.interface", "enable-animations", "false"],
        }
    }
}

fn scale_setting(bar_state: &BarState) -> Option<&Json> {
    bar_state.settings.get("look").and_then(|look| look.get("scale"))
}

/// What the user had before an aid was turned on, so that it comes back when the aid is turned off.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct PreviousSettings {
    /// The size and the theme in the bar's config. They are null if the config had none.
    scale: Json,
    theme: Json,
    /// GNOME's settings, by their keys.
    others: BTreeMap<String, String>,
}

/// Turns the aids on and off. What the user had before is saved in `file`.
#[derive(Debug, Default)]
pub struct AidSwitches {
    file: PathBuf,
    previous: PreviousSettings,
}

impl AidSwitches {
    pub fn read(file: PathBuf) -> Self {
        Self { previous: file::read(&file), file }
    }

    /// Turns an aid on or off in other apps, and returns the change that does the same in the bar's config.
    pub fn switch_aid(&mut self, aid: Aid, is_on: bool, bar_state: &BarState) -> Json {
        self.switch_in_other_apps(aid, is_on);
        let change = self.prepare_config_change(aid, is_on, bar_state);
        if is_on {
            file::save(&self.file, &self.previous);
        }
        change
    }

    fn prepare_config_change(&mut self, aid: Aid, is_on: bool, bar_state: &BarState) -> Json {
        // If the aid is on already, what it replaced has been saved before.
        let is_new = is_on && !aid.is_on(bar_state);
        match aid {
            Aid::LargeText => {
                if is_new {
                    self.previous.scale = scale_setting(bar_state).cloned().unwrap_or_default();
                }
                let scale =
                    if is_on { json!(LARGE_TEXT_PERCENT as i64) } else { self.previous.scale.clone() };
                json!({ "key": "look", "member": "scale", "value": scale })
            }
            Aid::HighContrast => {
                if is_new {
                    self.previous.theme = bar_state.settings.get("theme").cloned().unwrap_or_default();
                }
                let theme = if is_on {
                    json!(high_contrast_theme(bar_state))
                } else {
                    self.previous_theme(bar_state)
                };
                json!({ "key": "theme", "value": theme })
            }
            Aid::LessMotion => {
                json!({ "key": "reduceMotion", "value": if is_on { json!(true) } else { Json::Null } })
            }
        }
    }

    /// Returns the theme from before high contrast. If the set-up turned it on, that isn't known, and the
    /// first theme that is as light or as dark is used instead.
    fn previous_theme(&self, bar_state: &BarState) -> Json {
        if !self.previous.theme.is_null() {
            return self.previous.theme.clone();
        }
        let similar_themes = bar_state.themes.iter().filter(|theme| {
            theme.light == bar_state.theme.light && !theme.name.starts_with(HIGH_CONTRAST_PREFIX)
        });
        similar_themes
            .min_by(|a, b| a.order.total_cmp(&b.order))
            .map_or(Json::Null, |theme| json!(theme.name))
    }

    fn switch_in_other_apps(&mut self, aid: Aid, is_on: bool) {
        let [schema, key, on_value] = aid.gnome_setting();
        // Without gsettings, or without this setting, only the bar changes.
        let Some(current_value) = gsettings(&["get", schema, key]) else { return };
        if is_on && current_value != on_value {
            gsettings(&["set", schema, key, on_value]);
            self.previous.others.insert(key.into(), current_value);
        } else if !is_on && current_value == on_value {
            match self.previous.others.get(key) {
                Some(old_value) => gsettings(&["set", schema, key, old_value]),
                None => gsettings(&["reset", schema, key]),
            };
        }
    }
}

/// Returns the high-contrast theme that is light or dark like the current one.
fn high_contrast_theme(bar_state: &BarState) -> String {
    format!("{HIGH_CONTRAST_PREFIX}{}", if bar_state.theme.light { "light" } else { "dark" })
}

/// Runs gsettings and returns what it prints, or None if it fails.
fn gsettings(args: &[&str]) -> Option<String> {
    output_of(&[&["gsettings"], args].concat())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn new_bar_state(settings: &Json, is_light: bool) -> BarState {
        let theme = |name: &str, is_light: bool, order: f64| {
            json!({ "name": name, "scheme": "", "title": "", "variant": "", "light": is_light, "order": order,
                    "colors": {} })
        };
        let themes = [
            theme("highcontrast/light", true, 0.0),
            theme("nord/light", true, 2.0),
            theme("gruvbox/light", true, 1.0),
            theme("gruvbox/dark", false, 1.0),
        ];
        let current_theme = json!({ "name": "", "light": is_light });
        serde_json::from_value(json!({ "settings": settings, "theme": current_theme, "themes": themes }))
            .unwrap()
    }

    #[test]
    fn previous_settings_come_back() {
        let mut switches = AidSwitches::default();
        let old_state = new_bar_state(&json!({ "theme": "nord/light", "look": { "scale": 110 } }), true);
        let mut switch_aid = |aid, is_on, bar_state: &BarState| {
            switches.prepare_config_change(aid, is_on, bar_state)["value"].clone()
        };
        assert_eq!(switch_aid(Aid::LargeText, true, &old_state), 125);
        assert_eq!(switch_aid(Aid::HighContrast, true, &old_state), "highcontrast/light");
        assert_eq!(switch_aid(Aid::LessMotion, true, &old_state), true);

        let settings =
            json!({ "theme": "highcontrast/light", "look": { "scale": 125 }, "reduceMotion": true });
        let new_state = new_bar_state(&settings, true);
        assert!(Aid::ALL.iter().all(|(aid, _)| aid.is_on(&new_state) && !aid.is_on(&old_state)));
        // Turning on what is on already doesn't change what comes back.
        assert_eq!(switch_aid(Aid::LargeText, true, &new_state), 125);
        assert_eq!(switch_aid(Aid::LargeText, false, &new_state), 110);
        assert_eq!(switch_aid(Aid::HighContrast, false, &new_state), "nord/light");
        assert_eq!(switch_aid(Aid::LessMotion, false, &new_state), Json::Null);
    }

    #[test]
    fn what_the_set_up_turned_on_can_be_turned_off() {
        let mut switches = AidSwitches::default();
        let bar_state =
            new_bar_state(&json!({ "theme": "highcontrast/light", "look": { "scale": 125 } }), true);
        assert_eq!(switches.prepare_config_change(Aid::LargeText, false, &bar_state)["value"], Json::Null);
        assert_eq!(
            switches.prepare_config_change(Aid::HighContrast, false, &bar_state)["value"],
            "gruvbox/light"
        );
    }
}
