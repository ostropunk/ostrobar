//! What the bar's mode lets through while it is on. It is `"notifications"` of the mode in config.json.

use crate::{note::Note, streams};
use ostrobar_protocol::message::BarMode;
use serde_json::Value as Json;

/// The rules of a mode. `popup_apps` and `bell_apps` are patterns for the apps that are let through, and `streams` are
/// names of streams. With `None`, all of them are.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModeRules {
    popup_apps: Option<Vec<String>>,
    bell_apps: Option<Vec<String>>,
    popup_streams: Option<Vec<String>>,
    /// Critical notifications follow the rules too. Otherwise they always come through.
    is_critical_limited: bool,
}

/// What a mode keeps back of a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HeldPart {
    #[default]
    Nothing,
    /// The notification is in the list, but doesn't become a popup until the mode ends.
    Popup,
    /// The notification isn't in the list either.
    Everything,
}

impl ModeRules {
    pub fn from_mode(mode: Option<&BarMode>) -> Self {
        let Some(rules) = mode.and_then(|mode| mode.says.get("notifications")) else {
            return Self::default();
        };
        let read_names = |key: &str| {
            let names = rules.get(key)?.as_array()?;
            Some(names.iter().filter_map(Json::as_str).map(Into::into).collect())
        };
        let is_critical_limited = rules.get("critical") == Some(&Json::Bool(false));
        Self {
            popup_apps: read_names("popups"),
            bell_apps: read_names("bell"),
            popup_streams: read_names("streams"),
            is_critical_limited,
        }
    }

    pub fn held_part(&self, note: &Note, stream_name: &str) -> HeldPart {
        let is_let_through = |patterns: &Option<Vec<String>>| {
            patterns.as_ref().is_none_or(|patterns| streams::is_from_app(patterns, note))
        };
        let is_stream_let_through = self
            .popup_streams
            .as_ref()
            .is_none_or(|names| names.iter().any(|name| name.eq_ignore_ascii_case(stream_name)));
        if note.is_critical() && !self.is_critical_limited {
            HeldPart::Nothing
        } else if !is_let_through(&self.bell_apps) {
            HeldPart::Everything
        } else if !is_let_through(&self.popup_apps) || !is_stream_let_through {
            HeldPart::Popup
        } else {
            HeldPart::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::note::Urgency;
    use serde_json::json;

    #[test]
    fn what_comes_through() {
        let new_rules = |rules: Json| {
            let mode_settings = json!({ "notifications": rules }).as_object().cloned().unwrap();
            ModeRules::from_mode(Some(&BarMode { name: "game".into(), says: mode_settings }))
        };
        let new_note = |app: &str, urgency| Note { app: app.into(), urgency, ..Note::default() };
        let chat_rules = new_rules(json!({ "popups": ["^chat"], "bell": ["chat", "mail"] }));
        let held_part = |app| chat_rules.held_part(&new_note(app, Urgency::Normal), "rest");
        assert_eq!(
            [held_part("Chat"), held_part("mail"), held_part("other")],
            [HeldPart::Nothing, HeldPart::Popup, HeldPart::Everything]
        );
        assert_eq!(chat_rules.held_part(&new_note("other", Urgency::Critical), "rest"), HeldPart::Nothing);
        let no_popup_rules = new_rules(json!({ "popups": [], "critical": false }));
        assert_eq!(no_popup_rules.held_part(&new_note("chat", Urgency::Critical), "rest"), HeldPart::Popup);
        let stream_rules = new_rules(json!({ "streams": ["Chat"] }));
        assert_eq!(stream_rules.held_part(&new_note("a", Urgency::Normal), "chat"), HeldPart::Nothing);
        assert_eq!(stream_rules.held_part(&new_note("a", Urgency::Normal), "rest"), HeldPart::Popup);
        assert_eq!(
            ModeRules::from_mode(None).held_part(&new_note("a", Urgency::Low), "rest"),
            HeldPart::Nothing
        );
    }
}
