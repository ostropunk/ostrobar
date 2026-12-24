//! Groups of popups that each have a place of their own. They come from the setting `"streams"`.

use crate::note::Note;
use gio::glib::{Regex, RegexCompileFlags, RegexMatchFlags};
use ostrobar_pill::Settings;
use ostrobar_protocol::message::PopupSpot;
use serde_json::Value as Json;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stream {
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

/// Reads the streams from the settings. If none of them takes every notification, one called "rest" is added
/// last for what the others don't take.
pub fn read_streams(settings: &Settings) -> Vec<Stream> {
    let read_words = |stream_json: &Json, key: &str| {
        let values = stream_json.get(key)?.as_array()?;
        Some(values.iter().filter_map(Json::as_str).map(Into::into).collect())
    };
    let mut streams: Vec<Stream> = Vec::new();
    for stream_json in settings.get("streams").and_then(Json::as_array).into_iter().flatten() {
        let name = stream_json.get("name").and_then(Json::as_str).unwrap_or_default().to_lowercase();
        let name = name.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "-");
        if name.is_empty() || streams.iter().any(|stream| stream.name == name) {
            eprintln!("\"streams\": each needs a \"name\" of its own: {stream_json}");
            continue;
        }
        let place_json = stream_json.get("where").filter(|value| value.is_object());
        let spot = place_json.map(|place_json| {
            // "focused" means the screen that the user is on, which is `None` here.
            let mut spot: PopupSpot = serde_json::from_value(place_json.clone()).unwrap_or_else(|e| {
                eprintln!("\"streams\": the place of \"{name}\": {e}");
                PopupSpot::default()
            });
            spot.screen = spot.screen.filter(|screen| screen != "focused");
            spot
        });
        let is_over_fullscreen = stream_json.get("overlay") == Some(&Json::Bool(true));
        let is_captured = stream_json.get("captured").and_then(Json::as_bool);
        streams.push(Stream {
            name,
            app_patterns: read_words(stream_json, "apps"),
            urgencies: read_words(stream_json, "urgency"),
            spot,
            is_over_fullscreen,
            is_captured,
        });
    }
    if !streams.iter().any(Stream::accepts_all) {
        streams.push(Stream { name: "rest".into(), ..Stream::default() });
    }
    streams
}

impl Stream {
    fn accepts_all(&self) -> bool {
        self.app_patterns.is_none() && self.urgencies.is_none()
    }

    fn accepts(&self, note: &Note) -> bool {
        let is_right_urgency = |word: &String| word.eq_ignore_ascii_case(note.urgency.name());
        self.app_patterns.as_ref().is_none_or(|patterns| is_from_app(patterns, note))
            && self.urgencies.as_ref().is_none_or(|urgencies| urgencies.iter().any(is_right_urgency))
    }
}

/// Whether the notification's app matches one of the patterns.
pub fn is_from_app(patterns: &[String], note: &Note) -> bool {
    patterns.iter().any(|pattern| {
        let is_match = |text: &String| {
            let (compile_flags, match_flags) = (RegexCompileFlags::CASELESS, RegexMatchFlags::DEFAULT);
            Regex::match_simple(pattern.as_str(), text.as_str(), compile_flags, match_flags)
        };
        is_match(&note.entry) || is_match(&note.app)
    })
}

/// Returns the name of the first stream that takes the notification.
pub fn find_stream_name(streams: &[Stream], note: &Note) -> String {
    streams
        .iter()
        .find(|stream| stream.accepts(note))
        .or(streams.last())
        .map(|stream| stream.name.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::note::Urgency;
    use ostrobar_protocol::message::Corner;
    use serde_json::json;

    #[test]
    fn the_first_stream_that_accepts_it_gets_it() {
        let settings = json!({ "streams": [
            { "name": "Chat!", "apps": ["^disc", "twitch"], "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40 } },
            { "name": "loud", "urgency": ["Critical"], "overlay": true }, { "apps": [] }, { "name": "loud" }
        ] });
        let streams = read_streams(settings.as_object().unwrap());
        assert_eq!(
            streams.iter().map(|stream| stream.name.as_str()).collect::<Vec<_>>(),
            ["chat-", "loud", "rest"]
        );
        let spot = streams[0].spot.clone().unwrap();
        assert_eq!(
            (spot.screen.as_deref(), spot.corner, spot.x),
            (Some("DP-1"), Corner::BottomLeft, Some(40.0))
        );
        let new_note = |app: &str, urgency| Note { app: app.into(), urgency, ..Note::default() };
        assert_eq!(find_stream_name(&streams, &new_note("Discord", Urgency::Critical)), "chat-");
        assert_eq!(find_stream_name(&streams, &new_note("mydisc", Urgency::Critical)), "loud");
        assert_eq!(find_stream_name(&streams, &new_note("mydisc", Urgency::Low)), "rest");
    }
}
