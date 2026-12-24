//! Tests where boxes are placed, how texts are shown on a side bar, and what a screen reader says for a tab.

use ostrobar_core::{
    place::{Anchor, Room, Rows, places},
    side, spoken,
};
use ostrobar_protocol::view::View;
use serde_json::json;

const ROOM: Room = Room { length: 1000, before: 10, after: 8, gap: 4 };

fn center(start: &[i32], center: &[i32], end: &[i32], anchor: Option<Anchor>) -> Vec<i32> {
    let [_, at, _] = places(Rows { start, center, end }, ROOM, anchor);
    at
}

#[test]
fn the_outer_rows_sit_against_the_edges() {
    let [start, _, end] = places(Rows { start: &[50, 0, 30], center: &[], end: &[40, 20] }, ROOM, None);
    assert_eq!(start, [10, 64, 64], "one that's hidden takes no room, nor a gap");
    assert_eq!(end, [928, 972], "its last ends 8 before the edge");
}

#[test]
fn the_centre_is_in_the_middle_of_the_screen() {
    assert_eq!(center(&[], &[100, 60, 20], &[], None), [366, 470, 534], "the middle one");
    assert_eq!(center(&[], &[100, 60], &[], None), [398, 502], "the gap between two");
    assert_eq!(center(&[], &[100, 60], &[], Some(Anchor { index: 1, middle: 30 })), [366, 470]);
    // The anchor is a pill in the box, and not the middle of the box.
    assert_eq!(center(&[], &[60], &[], Some(Anchor { index: 0, middle: 10 })), [490]);
    assert!(center(&[], &[], &[], None).is_empty());
    assert_eq!(center(&[], &[0, 60], &[], None), [500, 500]);
}

#[test]
fn the_centre_moves_aside_for_the_others() {
    assert_eq!(center(&[500], &[100], &[], None), [514], "a gap after the start's");
    assert_eq!(center(&[], &[100], &[500], None), [388], "and before the end's");
    assert_eq!(center(&[450], &[100], &[450], None), [451], "no room: in the middle of what's left");
}

#[test]
fn a_text_stands_in_rows_on_a_side_bar() {
    let rows = |text, width| side::rows(text, width).map(|r| r.join("|"));
    assert_eq!(rows("21:34", 2).as_deref(), Some("21|34"));
    assert_eq!(rows("2026-11-30", 2).as_deref(), Some("20|26|·|11|·|30"));
    assert_eq!(rows("45 %", 2).as_deref(), Some("45"));
    assert_eq!(rows("14°", 4).as_deref(), Some("14°"));
    assert_eq!(rows("mån 3", 4).as_deref(), Some("mån|3"));
    assert_eq!(rows("Weather", 2), None);
    assert_eq!(rows("ab cd ef gh", 2), None, "too many words");
    assert_eq!(rows("", 2).as_deref(), Some(""));
    assert_eq!((side::glyphs("\u{f0e7} 45 ★"), side::letter("  élan")), ("\u{f0e7}★".into(), "É".into()));
}

#[test]
fn a_tab_is_said_with_what_it_shows() {
    let said = |name: &str, children: serde_json::Value| {
        let view = json!({ "name": name, "root": { "type": "line", "children": children } });
        serde_json::from_value::<View>(view).map(|v| spoken::tab(&v)).unwrap_or_default()
    };
    assert_eq!(
        said(
            "Weather",
            json!([{ "type": "glyph", "icon": "x" }, { "type": "text", "text": "\u{f0e7} 14°" }])
        ),
        "Weather: 14°"
    );
    assert_eq!(said("Workspace 2", json!([{ "type": "text", "text": "2" }])), "Workspace 2");
    assert_eq!(
        said("Train", json!([{ "type": "text", "text": "3 min", "spoken": "3 minutes" }])),
        "Train: 3 minutes"
    );
    assert_eq!(said("Mail", json!([{ "type": "badge", "count": 4 }])), "Mail: 4");
}

#[test]
fn what_is_new_in_a_card_is_found() {
    let news = |root: serde_json::Value| {
        serde_json::from_value(root).map(|root| spoken::news(&root)).unwrap_or_default()
    };
    let card = json!({ "type": "column", "children": [
        { "type": "text", "text": "Results" },
        { "type": "text", "text": "Nothing found", "announce": true },
        { "type": "line", "announce": true, "children": [{ "type": "text", "text": "2" }, { "type": "text", "text": "min", "spoken": "minutes" }] },
        { "type": "text", "text": "", "announce": true },
    ] });
    assert_eq!(news(card), ["Nothing found", "2 minutes"]);
}
