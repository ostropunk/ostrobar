//! The accessibility aids that are only settings, so that a switch on the page can turn them on and off:
//! large text, high contrast and less motion. Each switch changes the bar and the setting that other apps
//! read, which is GNOME's. The other aids need packages, or lines in `hyprland.lua`, so `ostrobar setup` sets
//! them up. The set-up can turn on these three as well, and uses the same values.

use crate::Got;
use ostrobar_pill::file;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, path::PathBuf, process::Command};

/// The size of large text in percent.
const LARGE: f64 = 125.0;
/// The names of the high-contrast themes begin with this.
const CONTRAST: &str = "highcontrast/";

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

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, its)| *its == name).map(|(aid, _)| *aid)
    }

    pub fn is_on(self, got: &Got) -> bool {
        match self {
            Self::LargeText => scale(got).and_then(Json::as_f64).is_some_and(|scale| scale >= LARGE),
            Self::HighContrast => got.setting("theme").starts_with(CONTRAST),
            Self::LessMotion => got.is_on("reduceMotion"),
        }
    }

    /// Returns GNOME's setting for the aid, as its schema, its key and the value that turns the aid on.
    fn in_other_apps(self) -> [&'static str; 3] {
        match self {
            Self::LargeText => ["org.gnome.desktop.interface", "text-scaling-factor", "1.25"],
            Self::HighContrast => ["org.gnome.desktop.a11y.interface", "high-contrast", "true"],
            Self::LessMotion => ["org.gnome.desktop.interface", "enable-animations", "false"],
        }
    }
}

fn scale(got: &Got) -> Option<&Json> {
    got.settings.get("look").and_then(|look| look.get("scale"))
}

/// What the user had before an aid was turned on, so that it comes back when the aid is turned off.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    /// The size and the theme in the bar's config. They are null if the config had none.
    scale: Json,
    theme: Json,
    /// GNOME's settings, by their keys.
    others: BTreeMap<String, String>,
}

/// Turns the aids on and off. What the user had before is saved in `file`.
#[derive(Debug, Default)]
pub struct Switches {
    file: PathBuf,
    before: Before,
}

impl Switches {
    pub fn read(file: PathBuf) -> Self {
        Self { before: file::read(&file), file }
    }

    /// Turns an aid on or off in other apps, and returns the change that does the same in the bar's config.
    pub fn turn(&mut self, aid: Aid, on: bool, got: &Got) -> Json {
        self.turn_in_other_apps(aid, on);
        let change = self.change(aid, on, got);
        if on {
            file::keep(&self.file, &self.before);
        }
        change
    }

    fn change(&mut self, aid: Aid, on: bool, got: &Got) -> Json {
        // If the aid is on already, what it replaced has been saved before.
        let is_new = on && !aid.is_on(got);
        match aid {
            Aid::LargeText => {
                if is_new {
                    self.before.scale = scale(got).cloned().unwrap_or_default();
                }
                let scale = if on { json!(LARGE as i64) } else { self.before.scale.clone() };
                json!({ "key": "look", "member": "scale", "value": scale })
            }
            Aid::HighContrast => {
                if is_new {
                    self.before.theme = got.settings.get("theme").cloned().unwrap_or_default();
                }
                let theme = if on { json!(with_contrast(got)) } else { self.theme_before(got) };
                json!({ "key": "theme", "value": theme })
            }
            Aid::LessMotion => {
                json!({ "key": "reduceMotion", "value": if on { json!(true) } else { Json::Null } })
            }
        }
    }

    /// Returns the theme from before high contrast. If the set-up turned it on, that isn't known, and the
    /// first theme that is as light or as dark is used instead.
    fn theme_before(&self, got: &Got) -> Json {
        if !self.before.theme.is_null() {
            return self.before.theme.clone();
        }
        let alike =
            got.themes.iter().filter(|one| one.light == got.theme.light && !one.name.starts_with(CONTRAST));
        alike.min_by(|a, b| a.order.total_cmp(&b.order)).map_or(Json::Null, |theme| json!(theme.name))
    }

    fn turn_in_other_apps(&mut self, aid: Aid, on: bool) {
        let [schema, key, wanted] = aid.in_other_apps();
        // Without gsettings, or without this setting, only the bar changes.
        let Some(now) = gsettings(&["get", schema, key]) else { return };
        if on && now != wanted {
            gsettings(&["set", schema, key, wanted]);
            self.before.others.insert(key.into(), now);
        } else if !on && now == wanted {
            match self.before.others.get(key) {
                Some(before) => gsettings(&["set", schema, key, before]),
                None => gsettings(&["reset", schema, key]),
            };
        }
    }
}

/// Returns the high-contrast theme that is light or dark like the current one.
fn with_contrast(got: &Got) -> String {
    format!("{CONTRAST}{}", if got.theme.light { "light" } else { "dark" })
}

/// Runs gsettings and returns what it prints, or None if it fails.
fn gsettings(args: &[&str]) -> Option<String> {
    let out = Command::new("gsettings").args(args).output().ok().filter(|out| out.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn got(settings: &Json, light: bool) -> Got {
        let theme = |name: &str, light: bool, order: f64| {
            json!({ "name": name, "scheme": "", "title": "", "variant": "", "light": light, "order": order,
                    "colors": {} })
        };
        let themes = [
            theme("highcontrast/light", true, 0.0),
            theme("nord/light", true, 2.0),
            theme("gruvbox/light", true, 1.0),
            theme("gruvbox/dark", false, 1.0),
        ];
        let now = json!({ "name": "", "light": light });
        serde_json::from_value(json!({ "settings": settings, "theme": now, "themes": themes })).unwrap()
    }

    #[test]
    fn what_was_there_before_comes_back() {
        let mut switches = Switches::default();
        let before = got(&json!({ "theme": "nord/light", "look": { "scale": 110 } }), true);
        let mut turn = |aid, on, got: &Got| switches.change(aid, on, got)["value"].clone();
        assert_eq!(turn(Aid::LargeText, true, &before), 125);
        assert_eq!(turn(Aid::HighContrast, true, &before), "highcontrast/light");
        assert_eq!(turn(Aid::LessMotion, true, &before), true);

        let now = json!({ "theme": "highcontrast/light", "look": { "scale": 125 }, "reduceMotion": true });
        let now = got(&now, true);
        assert!(Aid::ALL.iter().all(|(aid, _)| aid.is_on(&now) && !aid.is_on(&before)));
        // Turning on what is on already doesn't change what comes back.
        assert_eq!(turn(Aid::LargeText, true, &now), 125);
        assert_eq!(turn(Aid::LargeText, false, &now), 110);
        assert_eq!(turn(Aid::HighContrast, false, &now), "nord/light");
        assert_eq!(turn(Aid::LessMotion, false, &now), Json::Null);
    }

    #[test]
    fn what_the_set_up_turned_on_can_be_turned_off() {
        let mut switches = Switches::default();
        let now = got(&json!({ "theme": "highcontrast/light", "look": { "scale": 125 } }), true);
        assert_eq!(switches.change(Aid::LargeText, false, &now)["value"], Json::Null);
        assert_eq!(switches.change(Aid::HighContrast, false, &now)["value"], "gruvbox/light");
    }
}
