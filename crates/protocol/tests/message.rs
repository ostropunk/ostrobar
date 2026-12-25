use ostrobar_protocol::{
    line::{self, Line},
    message::{ElementValue, FromPill, ToPill},
    node::Kind,
    view::View,
};
use serde_json::json;
use std::io::{BufReader, Cursor};

#[test]
fn what_a_newer_pill_says_is_passed_by() {
    let message: FromPill = serde_json::from_value(json!({"msg": "dance", "steps": [1, 2]})).expect("read");
    assert_eq!(message, FromPill::Unknown);
    let view: View =
        serde_json::from_value(json!({"title": "a", "new": 1, "root": {"type": "column", "children": [
            {"type": "hologram", "id": "h", "depth": 3}, {"type": "text", "text": "still here", "new": true},
        ]}}))
        .expect("read");
    let [hologram, text] = view.root.children() else { panic!("{view:?}") };
    assert_eq!((hologram.id.as_deref(), &hologram.kind), (Some("h"), &Kind::Unknown));
    assert!(matches!(&text.kind, Kind::Text { text, .. } if text == "still here"));
}

#[test]
fn a_message_comes_back_as_it_was() {
    let line = json!({"msg": "show", "place": {"instance": "clock"}, "part": "tab", "view": {"title": "Clock",
        "root": {"type": "line", "children": [{"type": "text", "id": "t", "text": "07:40"}, {"type": "separator"}]}}});
    let message: FromPill = serde_json::from_value(line).expect("read");
    let json_text = serde_json::to_string(&message).expect("written");
    assert!(!json_text.contains('\n'));
    assert_eq!(serde_json::from_str::<FromPill>(&json_text).expect("read"), message);
}

#[test]
fn a_pill_is_told_apart_that_it_is_shown_and_that_the_user_is_away() {
    let message = ToPill::Visible { visible: true, user_away: true };
    let json = serde_json::to_value(&message).expect("written");
    assert_eq!(json, json!({"msg": "visible", "visible": true, "userAway": true}));
    // An older bar doesn't say whether the user is away.
    let message: ToPill = serde_json::from_value(json!({"msg": "visible", "visible": true})).expect("read");
    assert_eq!(message, ToPill::Visible { visible: true, user_away: false });
}

#[test]
fn a_secret_never_shows_in_debug() {
    let value: ElementValue = serde_json::from_value(json!({"secret": "hunter2"})).expect("read");
    assert_eq!(format!("{value:?}"), "(secret)");
}

#[test]
fn lines_are_read_within_the_limit() {
    // With a buffer of only 3 bytes, the lines arrive in pieces.
    let mut reader = BufReader::with_capacity(3, Cursor::new(b"short\nfar too long\n\xff\n\nlast".to_vec()));
    let mut read_next = || line::read_line(&mut reader, 5).expect("read");
    assert_eq!(read_next(), Line::Text("short".into()));
    assert_eq!(read_next(), Line::Refused("too long"));
    assert_eq!(read_next(), Line::Refused("not UTF-8"));
    assert_eq!(read_next(), Line::Text(String::new()));
    assert_eq!(read_next(), Line::Text("last".into()));
    assert_eq!(read_next(), Line::End);
}
