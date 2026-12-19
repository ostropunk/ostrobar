//! What the bar's mode lets through while it's on: its `"notifications"` in config.json.

use crate::{note::Note, streams};
use ostrobar_protocol::message::BarMode;
use serde_json::Value as Json;

/// Patterns for the apps, and the streams' names; none: all of them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rules {
    popups: Option<Vec<String>>,
    bell: Option<Vec<String>>,
    streams: Option<Vec<String>>,
    /// Critical ones don't come through whatever the others say.
    no_critical: bool,
}

/// What becomes of one that comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Back {
    #[default]
    No,
    /// It's in the list, but doesn't pop up until the mode ends.
    Popup,
    /// Nor is it in the list.
    All,
}

impl Rules {
    pub fn of(mode: Option<&BarMode>) -> Self {
        let Some(rules) = mode.and_then(|mode| mode.says.get("notifications")) else {
            return Self::default();
        };
        let words = |key: &str| {
            let all = rules.get(key)?.as_array()?;
            Some(all.iter().filter_map(Json::as_str).map(Into::into).collect())
        };
        let no_critical = rules.get("critical") == Some(&Json::Bool(false));
        Self { popups: words("popups"), bell: words("bell"), streams: words("streams"), no_critical }
    }

    pub fn keeps(&self, note: &Note, stream: &str) -> Back {
        let lets = |apps: &Option<Vec<String>>| apps.as_ref().is_none_or(|all| streams::is_from(all, note));
        let pops = self.streams.as_ref().is_none_or(|all| all.iter().any(|s| s.eq_ignore_ascii_case(stream)));
        if note.is_critical() && !self.no_critical {
            Back::No
        } else if !lets(&self.bell) {
            Back::All
        } else if !lets(&self.popups) || !pops {
            Back::Popup
        } else {
            Back::No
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
        let rules = |rules: Json| {
            let says = json!({ "notifications": rules }).as_object().cloned().unwrap();
            Rules::of(Some(&BarMode { name: "game".into(), says }))
        };
        let note = |app: &str, urgency| Note { app: app.into(), urgency, ..Note::default() };
        let chat = rules(json!({ "popups": ["^chat"], "bell": ["chat", "mail"] }));
        let keeps = |app| chat.keeps(&note(app, Urgency::Normal), "rest");
        assert_eq!([keeps("Chat"), keeps("mail"), keeps("other")], [Back::No, Back::Popup, Back::All]);
        assert_eq!(chat.keeps(&note("other", Urgency::Critical), "rest"), Back::No);
        let none = rules(json!({ "popups": [], "critical": false }));
        assert_eq!(none.keeps(&note("chat", Urgency::Critical), "rest"), Back::Popup);
        let one = rules(json!({ "streams": ["Chat"] }));
        assert_eq!(one.keeps(&note("a", Urgency::Normal), "chat"), Back::No);
        assert_eq!(one.keeps(&note("a", Urgency::Normal), "rest"), Back::Popup);
        assert_eq!(Rules::of(None).keeps(&note("a", Urgency::Low), "rest"), Back::No);
    }
}
