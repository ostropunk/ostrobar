//! Tests where boxes are placed, how texts are shown on a side bar, and what a screen reader says for a tab.

use ostrobar_core::{
    box_positions::{BarSpace, CenterAnchor, RowBoxLengths, box_positions},
    side, spoken,
};
use ostrobar_protocol::view::View;
use serde_json::json;

const BAR_SPACE: BarSpace = BarSpace { length: 1000, space_before: 10, space_after: 8, gap: 4 };

fn center_positions(start: &[i32], center: &[i32], end: &[i32], anchor: Option<CenterAnchor>) -> Vec<i32> {
    let [_, positions, _] = box_positions(RowBoxLengths { start, center, end }, BAR_SPACE, anchor);
    positions
}

#[test]
fn the_outer_rows_sit_against_the_edges() {
    let [start, _, end] =
        box_positions(RowBoxLengths { start: &[50, 0, 30], center: &[], end: &[40, 20] }, BAR_SPACE, None);
    assert_eq!(start, [10, 64, 64], "one that's hidden takes no room, nor a gap");
    assert_eq!(end, [928, 972], "its last ends 8 before the edge");
}

#[test]
fn the_centre_is_in_the_middle_of_the_screen() {
    assert_eq!(center_positions(&[], &[100, 60, 20], &[], None), [366, 470, 534], "the middle one");
    assert_eq!(center_positions(&[], &[100, 60], &[], None), [398, 502], "the gap between two");
    assert_eq!(
        center_positions(&[], &[100, 60], &[], Some(CenterAnchor { index: 1, middle: 30 })),
        [366, 470]
    );
    // The anchor is a pill in the box, and not the middle of the box.
    assert_eq!(center_positions(&[], &[60], &[], Some(CenterAnchor { index: 0, middle: 10 })), [490]);
    assert!(center_positions(&[], &[], &[], None).is_empty());
    assert_eq!(center_positions(&[], &[0, 60], &[], None), [500, 500]);
}

#[test]
fn the_centre_moves_aside_for_the_others() {
    assert_eq!(center_positions(&[500], &[100], &[], None), [514], "a gap after the start's");
    assert_eq!(center_positions(&[], &[100], &[500], None), [388], "and before the end's");
    assert_eq!(
        center_positions(&[450], &[100], &[450], None),
        [451],
        "no room: in the middle of what's left"
    );
}

#[test]
fn a_text_stands_in_rows_on_a_side_bar() {
    let joined_rows = |text, width| side::split_into_rows(text, width).map(|rows| rows.join("|"));
    assert_eq!(joined_rows("21:34", 2).as_deref(), Some("21|34"));
    assert_eq!(joined_rows("2026-11-30", 2).as_deref(), Some("20|26|·|11|·|30"));
    assert_eq!(joined_rows("45 %", 2).as_deref(), Some("45"));
    assert_eq!(joined_rows("14°", 4).as_deref(), Some("14°"));
    assert_eq!(joined_rows("mån 3", 4).as_deref(), Some("mån|3"));
    assert_eq!(joined_rows("Weather", 2), None);
    assert_eq!(joined_rows("ab cd ef gh", 2), None, "too many words");
    assert_eq!(joined_rows("", 2).as_deref(), Some(""));
    assert_eq!(
        (side::icons_in("\u{f0e7} 45 ★"), side::first_letter("  élan")),
        ("\u{f0e7}★".into(), "É".into())
    );
}

#[test]
fn a_tab_is_said_with_what_it_shows() {
    let description = |title: &str, children: serde_json::Value| {
        let view = json!({ "title": title, "root": { "type": "line", "children": children } });
        serde_json::from_value::<View>(view).map(|view| spoken::tab_description(&view)).unwrap_or_default()
    };
    assert_eq!(
        description(
            "Weather",
            json!([{ "type": "glyph", "icon": "x" }, { "type": "text", "text": "\u{f0e7} 14°" }])
        ),
        "Weather: 14°"
    );
    assert_eq!(description("Workspace 2", json!([{ "type": "text", "text": "2" }])), "Workspace 2");
    assert_eq!(
        description("Train", json!([{ "type": "text", "text": "3 min", "spoken": "3 minutes" }])),
        "Train: 3 minutes"
    );
    assert_eq!(description("Mail", json!([{ "type": "badge", "count": 4 }])), "Mail: 4");
}

#[test]
fn what_is_new_in_a_card_is_found() {
    let announced = |root: serde_json::Value| {
        serde_json::from_value(root).map(|root| spoken::announced_texts(&root)).unwrap_or_default()
    };
    let card = json!({ "type": "column", "children": [
        { "type": "text", "text": "Results" },
        { "type": "text", "text": "Nothing found", "announce": true },
        { "type": "line", "announce": true, "children": [{ "type": "text", "text": "2" }, { "type": "text", "text": "min", "spoken": "minutes" }] },
        { "type": "text", "text": "", "announce": true },
    ] });
    assert_eq!(announced(card), ["Nothing found", "2 minutes"]);
}
