//! Groups of popups that each have a place of their own. They come from the setting `"streams"`.

use crate::note::Note;
use gio::glib::{Regex, RegexCompileFlags, RegexMatchFlags};
use ostrobar_pill::Settings;
use ostrobar_protocol::message::Spot;
use serde_json::Value as Json;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stream {
    pub name: String,
    /// Patterns for the apps. With `None`, it is any app.
    apps: Option<Vec<String>>,
    urgency: Option<Vec<String>>,
    /// Where the popups are shown. With `None`, it is under the bell.
    pub spot: Option<Spot>,
    /// The popups are also shown on top of a fullscreen window.
    pub over: bool,
    /// Whether screenshots show the popups. With `None`, the user's setting for all popups decides.
    pub captured: Option<bool>,
}

/// Reads the streams from the settings. If none of them takes every notification, one called "rest" is added
/// last for what the others don't take.
pub fn read(settings: &Settings) -> Vec<Stream> {
    let words = |one: &Json, key: &str| {
        let all = one.get(key)?.as_array()?;
        Some(all.iter().filter_map(Json::as_str).map(Into::into).collect())
    };
    let mut all: Vec<Stream> = Vec::new();
    for one in settings.get("streams").and_then(Json::as_array).into_iter().flatten() {
        let name = one.get("name").and_then(Json::as_str).unwrap_or_default().to_lowercase();
        let name = name.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "-");
        if name.is_empty() || all.iter().any(|s| s.name == name) {
            eprintln!("\"streams\": each needs a \"name\" of its own: {one}");
            continue;
        }
        let place = one.get("where").filter(|place| place.is_object());
        let spot = place.map(|place| {
            // "focused" means the screen that the user is on, which is `None` here.
            let mut spot: Spot = serde_json::from_value(place.clone()).unwrap_or_else(|e| {
                eprintln!("\"streams\": the place of \"{name}\": {e}");
                Spot::default()
            });
            spot.screen = spot.screen.filter(|screen| screen != "focused");
            spot
        });
        let over = one.get("overlay") == Some(&Json::Bool(true));
        let captured = one.get("captured").and_then(Json::as_bool);
        all.push(Stream {
            name,
            apps: words(one, "apps"),
            urgency: words(one, "urgency"),
            spot,
            over,
            captured,
        });
    }
    if !all.iter().any(Stream::takes_all) {
        all.push(Stream { name: "rest".into(), ..Stream::default() });
    }
    all
}

impl Stream {
    fn takes_all(&self) -> bool {
        self.apps.is_none() && self.urgency.is_none()
    }

    fn takes(&self, note: &Note) -> bool {
        let urgent = |word: &String| word.eq_ignore_ascii_case(note.urgency.word());
        self.apps.as_ref().is_none_or(|all| is_from(all, note))
            && self.urgency.as_ref().is_none_or(|all| all.iter().any(urgent))
    }
}

/// Whether the notification's app matches one of the patterns.
pub fn is_from(apps: &[String], note: &Note) -> bool {
    apps.iter().any(|pattern| {
        let of = |text: &String| {
            let (compile, matches) = (RegexCompileFlags::CASELESS, RegexMatchFlags::DEFAULT);
            Regex::match_simple(pattern.as_str(), text.as_str(), compile, matches)
        };
        of(&note.entry) || of(&note.app)
    })
}

/// Returns the name of the first stream that takes the notification.
pub fn of(all: &[Stream], note: &Note) -> String {
    all.iter().find(|stream| stream.takes(note)).or(all.last()).map(|s| s.name.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::note::Urgency;
    use ostrobar_protocol::message::Corner;
    use serde_json::json;

    #[test]
    fn the_first_that_takes_it() {
        let settings = json!({ "streams": [
            { "name": "Chat!", "apps": ["^disc", "twitch"], "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40 } },
            { "name": "loud", "urgency": ["Critical"], "overlay": true }, { "apps": [] }, { "name": "loud" }
        ] });
        let all = read(settings.as_object().unwrap());
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["chat-", "loud", "rest"]);
        let spot = all[0].spot.clone().unwrap();
        assert_eq!(
            (spot.screen.as_deref(), spot.corner, spot.x),
            (Some("DP-1"), Corner::BottomLeft, Some(40.0))
        );
        let note = |app: &str, urgency| Note { app: app.into(), urgency, ..Note::default() };
        assert_eq!(of(&all, &note("Discord", Urgency::Critical)), "chat-");
        assert_eq!(of(&all, &note("mydisc", Urgency::Critical)), "loud");
        assert_eq!(of(&all, &note("mydisc", Urgency::Low)), "rest");
    }
}
