//! Groups of popups that each have a place of their own. They come from the setting `"popupGroups"`.

use crate::notification::Notification;
use gio::glib::{Regex, RegexCompileFlags, RegexMatchFlags};
use ostrobar_pill::Settings;
use ostrobar_protocol::message::PopupSpot;
use serde_json::Value as Json;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PopupGroup {
    pub name: String,
    /// Patterns for the apps. With `None`, it is any app.
    app_patterns: Option<Vec<String>>,
    urgencies: Option<Vec<String>>,
    /// Where the popups are shown. With `None`, it is under the bell.
    pub spot: Option<PopupSpot>,
    /// The popups are also shown on top of a fullscreen window.
    pub is_over_fullscreen: bool,
    /// Whether screenshots show the popups. With `None`, the user's setting for all popups decides.
    pub is_captured: Option<bool>,
}

/// Reads the groups from the settings. If none of them takes every notification, one called "rest" is added
/// last for what the others don't take.
pub fn read_popup_groups(settings: &Settings) -> Vec<PopupGroup> {
    let read_words = |group_json: &Json, key: &str| {
        let values = group_json.get(key)?.as_array()?;
        Some(values.iter().filter_map(Json::as_str).map(Into::into).collect())
    };
    let mut popup_groups: Vec<PopupGroup> = Vec::new();
    for group_json in settings.get("popupGroups").and_then(Json::as_array).into_iter().flatten() {
        let name = group_json.get("name").and_then(Json::as_str).unwrap_or_default().to_lowercase();
        let name = name.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "-");
        if name.is_empty() || popup_groups.iter().any(|popup_group| popup_group.name == name) {
            eprintln!("\"popupGroups\": each needs a \"name\" of its own: {group_json}");
            continue;
        }
        let place_json = group_json.get("where").filter(|value| value.is_object());
        let spot = place_json.map(|place_json| {
            // "focused" means the screen that the user is on, which is `None` here.
            let mut spot: PopupSpot = serde_json::from_value(place_json.clone()).unwrap_or_else(|e| {
                eprintln!("\"popupGroups\": the place of \"{name}\": {e}");
                PopupSpot::default()
            });
            spot.screen = spot.screen.filter(|screen| screen != "focused");
            spot
        });
        let is_over_fullscreen = group_json.get("aboveFullscreen") == Some(&Json::Bool(true));
        let is_captured = group_json.get("captured").and_then(Json::as_bool);
        popup_groups.push(PopupGroup {
            name,
            app_patterns: read_words(group_json, "apps"),
            urgencies: read_words(group_json, "urgency"),
            spot,
            is_over_fullscreen,
            is_captured,
        });
    }
    if !popup_groups.iter().any(PopupGroup::accepts_all) {
        popup_groups.push(PopupGroup { name: "rest".into(), ..PopupGroup::default() });
    }
    popup_groups
}

impl PopupGroup {
    /// Returns a group that no notification belongs to.
    pub fn empty(name: &str) -> Self {
        Self { name: name.into(), ..Self::default() }
    }

    fn accepts_all(&self) -> bool {
        self.app_patterns.is_none() && self.urgencies.is_none()
    }

    fn accepts(&self, notification: &Notification) -> bool {
        let is_right_urgency = |word: &String| word.eq_ignore_ascii_case(notification.urgency.name());
        self.app_patterns.as_ref().is_none_or(|patterns| is_from_app(patterns, notification))
            && self.urgencies.as_ref().is_none_or(|urgencies| urgencies.iter().any(is_right_urgency))
    }
}

/// Whether the notification's app matches one of the patterns.
pub fn is_from_app(patterns: &[String], notification: &Notification) -> bool {
    patterns.iter().any(|pattern| {
        let is_match = |text: &String| {
            let (compile_flags, match_flags) = (RegexCompileFlags::CASELESS, RegexMatchFlags::DEFAULT);
            Regex::match_simple(pattern.as_str(), text.as_str(), compile_flags, match_flags)
        };
        is_match(&notification.entry) || is_match(&notification.app)
    })
}

/// Returns the name of the first group that takes the notification.
pub fn find_popup_group_name(popup_groups: &[PopupGroup], notification: &Notification) -> String {
    popup_groups
        .iter()
        .find(|popup_group| popup_group.accepts(notification))
        .or(popup_groups.last())
        .map(|popup_group| popup_group.name.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::notification::Urgency;
    use ostrobar_protocol::message::Corner;
    use serde_json::json;

    #[test]
    fn the_first_popup_group_that_accepts_it_gets_it() {
        let settings = json!({ "popupGroups": [
            { "name": "Chat!", "apps": ["^disc", "twitch"], "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40 } },
            { "name": "loud", "urgency": ["Critical"], "aboveFullscreen": true }, { "apps": [] }, { "name": "loud" }
        ] });
        let popup_groups = read_popup_groups(settings.as_object().unwrap());
        assert_eq!(
            popup_groups.iter().map(|popup_group| popup_group.name.as_str()).collect::<Vec<_>>(),
            ["chat-", "loud", "rest"]
        );
        let spot = popup_groups[0].spot.clone().unwrap();
        assert_eq!(
            (spot.screen.as_deref(), spot.corner, spot.x),
            (Some("DP-1"), Corner::BottomLeft, Some(40.0))
        );
        let new_notification =
            |app: &str, urgency| Notification { app: app.into(), urgency, ..Notification::default() };
        assert_eq!(
            find_popup_group_name(&popup_groups, &new_notification("Discord", Urgency::Critical)),
            "chat-"
        );
        assert_eq!(
            find_popup_group_name(&popup_groups, &new_notification("mydisc", Urgency::Critical)),
            "loud"
        );
        assert_eq!(find_popup_group_name(&popup_groups, &new_notification("mydisc", Urgency::Low)), "rest");
    }
}
