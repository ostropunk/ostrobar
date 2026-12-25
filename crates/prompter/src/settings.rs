//! `"prompter"` in config.json, and what the prompter can be told to do.

use ostrobar_core::{Object, keys::Key};
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Forward,
    Back,
    NextLine,
    PreviousLine,
    Faster,
    Slower,
    Restart,
    Paste,
    Close,
}

impl Action {
    /// Every action, with its name in the settings and as a command.
    pub const ALL: [(Self, &str); 10] = [
        (Self::Toggle, "toggle"),
        (Self::Forward, "forward"),
        (Self::Back, "back"),
        (Self::NextLine, "nextLine"),
        (Self::PreviousLine, "previousLine"),
        (Self::Faster, "faster"),
        (Self::Slower, "slower"),
        (Self::Restart, "restart"),
        (Self::Paste, "paste"),
        (Self::Close, "close"),
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known_name)| *known_name == name).map(|(action, _)| *action)
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub words_per_minute: f64,
    pub speed_step: f64,
    /// The size of the text, in pixels at 100 % scale.
    pub text_size: f64,
    /// The size of the box, in percent of the screen's.
    pub width: f64,
    pub height: f64,
    pub is_mirrored: bool,
    pub is_hidden_in_captures: bool,
    /// The seconds before the text starts.
    pub countdown: f64,
    keys: Vec<(Key, Action)>,
}

impl Settings {
    /// `defaults` are the settings that the bar comes with. They are used for what the user has left out or written wrongly.
    pub fn new(user_settings: Option<&Json>, defaults: Option<&Json>) -> Self {
        let value_of =
            |name: &str| [user_settings, defaults].map(|settings| settings.and_then(|all| all.get(name)));
        let number = |name: &str, min: f64, max: f64| {
            value_of(name).into_iter().flatten().find_map(Json::as_f64).unwrap_or(min).clamp(min, max)
        };
        let is_on = |name: &str| value_of(name).into_iter().flatten().find_map(Json::as_bool);
        let [user_keys, default_keys] = value_of("keys").map(|keys| keys.and_then(Json::as_object));
        Self {
            words_per_minute: number("wordsPerMinute", 20.0, 600.0),
            speed_step: number("speedStep", 1.0, 100.0),
            text_size: number("textSize", 10.0, 300.0),
            width: number("width", 10.0, 100.0),
            // The lines below the text need some of the screen too.
            height: number("height", 10.0, 80.0),
            is_mirrored: is_on("mirrored").unwrap_or_default(),
            is_hidden_in_captures: is_on("hiddenInCaptures").unwrap_or(true),
            countdown: number("countdown", 0.0, 60.0),
            keys: read_keys(user_keys, default_keys),
        }
    }

    /// Returns the first key for an action, as it is written in the settings.
    pub fn key_for(&self, action: Action) -> Option<&str> {
        self.keys.iter().find(|(_, known_action)| *known_action == action).map(|(key, _)| key.name())
    }

    pub fn action_for(&self, key: &Key) -> Option<Action> {
        self.keys.iter().find(|(known_key, _)| known_key == key).map(|(_, action)| *action)
    }
}

/// Reads the keys of each action. The user's keys for an action replace its usual ones.
fn read_keys(user_keys: Option<&Object>, default_keys: Option<&Object>) -> Vec<(Key, Action)> {
    let mut keys = Vec::new();
    for (is_users, part) in [(true, user_keys), (false, default_keys)] {
        for (action, name) in Action::ALL {
            // What isn't a list is a mistake, and the usual keys stay.
            let is_replaced =
                !is_users && user_keys.and_then(|user_keys| user_keys.get(name)).is_some_and(Json::is_array);
            let key_texts = part.and_then(|part| part.get(name)).and_then(Json::as_array);
            for key_text in key_texts.into_iter().flatten().filter(|_| !is_replaced) {
                match key_text.as_str().and_then(Key::from_text) {
                    Some(key) => keys.push((key, action)),
                    None => {
                        eprintln!("ostrobar prompter: {key_text} isn't a key that can be used for {name}")
                    }
                }
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_core::json_text;
    use serde_json::json;
    use std::{fs, path::Path};

    fn settings_with(user_settings: Json) -> Settings {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config.default.json");
        let defaults = json_text::read_json(&fs::read_to_string(file).unwrap()).unwrap();
        Settings::new(Some(&user_settings), defaults.get("prompter"))
    }

    fn action_for(settings: &Settings, key: &str) -> Option<Action> {
        settings.action_for(&Key::from_text(key).unwrap())
    }

    #[test]
    fn every_action_has_a_key_of_its_own() {
        let settings = settings_with(json!({}));
        for (action, name) in Action::ALL {
            assert!(settings.keys.iter().any(|(_, known_action)| *known_action == action), "{name}");
        }
        // What a presenter's remote sends.
        let remote_keys = ["PageDown", "PageUp", "b", "F5"].map(|key| action_for(&settings, key));
        assert_eq!(remote_keys, [Action::Forward, Action::Back, Action::Toggle, Action::Toggle].map(Some));
    }

    #[test]
    fn the_users_keys_replace_the_usual_ones() {
        let settings = settings_with(
            json!({ "keys": { "toggle": ["PageDown"], "faster": ["what"], "forward": [], "back": "x" } }),
        );
        assert_eq!(action_for(&settings, "PageDown"), Some(Action::Toggle));
        assert_eq!((action_for(&settings, "Space"), action_for(&settings, "Right")), (None, None));
        assert_eq!(action_for(&settings, "PageUp"), Some(Action::Back));
    }

    #[test]
    fn only_a_clear_no_shows_the_text_in_captures() {
        let is_hidden = |settings| settings_with(settings).is_hidden_in_captures;
        assert!(is_hidden(json!({})) && is_hidden(json!({ "hiddenInCaptures": "false" })));
        assert!(!is_hidden(json!({ "hiddenInCaptures": false })));
    }

    #[test]
    fn numbers_stay_within_their_limits() {
        let settings = settings_with(json!({ "width": 1000, "countdown": -5, "textSize": "large" }));
        assert_eq!((settings.width, settings.countdown, settings.text_size), (100.0, 0.0, 40.0));
        assert!(!settings.is_mirrored);
        assert_eq!(settings.key_for(Action::Paste), Some("Ctrl+v"));
    }
}
