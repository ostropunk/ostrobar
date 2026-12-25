//! Tests the bar's rows when pills are added or removed.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{Object, edit, json_text, rows};
use serde_json::{Value as Json, json};

const KNOWN_PILLS: [&str; 10] =
    ["workspaces", "music", "cava", "clock", "calendar", "mail", "sound", "network", "settings", "power"];

fn pill_names(names: &[&str]) -> rows::PillNames {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn object(value: Json) -> Object {
    value.as_object().cloned().unwrap()
}

fn default_rows() -> Object {
    object(json!({
        "left": ["workspaces", { "music": ["cava", "music"] }],
        "center": [{ "clock": ["calendar", "clock"], "anchor": true }, "mail"],
        "right": [{ "connections": ["sound", "network"] }, { "session": ["settings", "power"] }],
    }))
}

fn rows_with(bar: Json, chosen_pills: &[&str]) -> Json {
    Json::Object(rows::rows_with_pills(
        &object(bar),
        &default_rows(),
        &pill_names(chosen_pills),
        &pill_names(&KNOWN_PILLS),
    ))
}

#[test]
fn pills_are_found_wherever_they_are() {
    let bar = json!({ "top": { "left": [{ "clock": ["mail"] }] }, "side": { "right": { "top": [{ "sound": { "power": 1 } }, "nope"] } } });
    assert_eq!(
        rows::known_names_in(&bar, &pill_names(&KNOWN_PILLS)),
        pill_names(&["mail", "sound"]),
        "a box's name isn't a pill"
    );
}

#[test]
fn those_taken_off_go_and_the_rest_stays() {
    let bar = json!({ "left": ["mine", { "clock": ["calendar", "clock"], "cardsOpenTowards": "left" }], "right": [{ "sound": { "level": false } }, { "x": ["mail"] }] });
    assert_eq!(
        rows_with(bar, &["clock", "sound"]),
        json!({ "left": ["mine", { "clock": ["clock"], "cardsOpenTowards": "left" }], "right": [{ "sound": { "level": false } }] }),
        "one that isn't known is the user's own"
    );
}

#[test]
fn new_ones_go_where_the_default_bar_has_them() {
    // The pill goes into its box, in the same order as on the default bar.
    let bar = json!({ "center": [{ "clock": ["clock"] }], "right": ["network", { "session": ["power"] }] });
    assert_eq!(
        rows_with(bar, &["clock", "calendar", "mail", "network", "power", "settings", "sound", "workspaces"]),
        json!({
            "center": [{ "clock": ["calendar", "clock"] }, "mail"],
            "right": ["network", { "connections": ["sound"] }, { "session": ["settings", "power"] }],
            "left": ["workspaces"],
        })
    );
    // A pill of the user's own goes before ⚙ and ⏻.
    let known_names = pill_names(&[&KNOWN_PILLS[..], &["mine"]].concat());
    let bar = object(json!({ "right": ["sound", "settings"] }));
    let bar = rows::rows_with_pills(
        &bar,
        &default_rows(),
        &pill_names(&["sound", "settings", "mine"]),
        &known_names,
    );
    assert_eq!(Json::Object(bar), json!({ "right": ["sound", "mine", "settings"] }));
    // If one of the pills that are last on the default bar is somewhere else in the row, that makes no
    // difference.
    let bar = object(json!({ "right": ["power", "sound", "settings"] }));
    let bar = rows::rows_with_pills(
        &bar,
        &default_rows(),
        &pill_names(&["power", "sound", "settings", "mine"]),
        &known_names,
    );
    assert_eq!(Json::Object(bar), json!({ "right": ["power", "sound", "mine", "settings"] }));
    // Pills that share a box with the pill on the default bar aren't added if they aren't known.
    let bar = rows::rows_with_pills(
        &Object::new(),
        &default_rows(),
        &pill_names(&["power"]),
        &pill_names(&["power"]),
    );
    assert_eq!(Json::Object(bar), json!({ "right": [{ "session": ["power"] }] }));
    // With no pills chosen and no rows, nothing is added. With all pills chosen, the result is the default
    // bar.
    assert_eq!(rows_with(json!({}), &[]), json!({}));
    assert_eq!(rows_with(json!({}), &KNOWN_PILLS), Json::Object(default_rows()));
}

#[test]
fn rows_on_edges_of_their_own() {
    let bar =
        json!({ "bottom": { "left": ["clock"], "width": "wide" }, "side": { "left": { "top": ["mail"] } } });
    assert_eq!(
        rows_with(bar, &["clock", "sound"]),
        json!({ "bottom": { "left": ["clock"], "width": "wide", "right": [{ "connections": ["sound"] }] }, "side": { "left": { "top": [] } } })
    );
    assert_eq!(
        rows_with(json!({ "side": { "right": { "top": ["clock"] } } }), &["clock", "power"]),
        json!({ "side": { "right": { "top": ["clock"], "bottom": [{ "session": ["power"] }] } } })
    );
}

#[test]
fn the_rows_are_written_on_lines_of_their_own() {
    let source = "// mine\n{\n    // the theme\n    \"theme\": \"nord/dark\"\n}\n";
    let bar = object(
        json!({ "left": ["clock", { "x": ["mail"], "cardsOpenTowards": "left" }], "right": [], "top": { "left": ["sound"] } }),
    );
    let new_text = edit::set_rows(source, "bar", &bar).unwrap();
    assert_eq!(
        new_text,
        "// mine\n{\n    \"bar\": {\n        \"left\": [\n            \"clock\",\n            { \"x\": [\"mail\"], \"cardsOpenTowards\": \"left\" }\n        ],\n        \
         \"right\": [],\n        \"top\": {\n            \"left\": [\n                \"sound\"\n            ]\n        }\n    },\n    \
         // the theme\n    \"theme\": \"nord/dark\"\n}\n"
    );
    assert_eq!(json_text::read_json(&new_text).unwrap()["bar"], Json::Object(bar));
}

#[test]
fn where_one_of_several_is() {
    let config = object(json!({
        "bar": { "left": [{ "button": { "id": "a" } }, { "mine": ["clock", { "button": { "id": "b" } }] }], "right": ["button"] },
        "monitors": { "DP-1": { "top": { "right": [{ "button": { "id": "a", "hiddenByCards": true } }] } } },
    }));
    let rows_with_button = |settings: Json| rows::rows_with_entry(&config, "button", &object(settings));
    assert_eq!(rows_with_button(json!({ "id": "a" })), ["bar/left", "monitors/DP-1/top/right"]);
    assert_eq!(rows_with_button(json!({ "id": "b" })), ["bar/left"]);
    assert_eq!(rows_with_button(json!({})), ["bar/right"]);
    assert!(rows_with_button(json!({ "id": "c" })).is_empty());
}

#[test]
fn where_a_new_pill_goes() {
    let default_row_path = |config: serde_json::Value| rows::default_row_path(config.as_object().unwrap());
    assert_eq!(default_row_path(json!({})), "bar/right");
    assert_eq!(default_row_path(json!({ "bar": { "left": [], "bottom": {} } })), "bar/right");
    assert_eq!(default_row_path(json!({ "bar": { "bottom": { "left": [] } } })), "bar/bottom/right");
    assert_eq!(default_row_path(json!({ "bar": { "side": { "left": {} } } })), "bar/side/left/bottom");
    assert_eq!(
        default_row_path(json!({ "bar": { "top": 1 }, "monitors": { "A": { "left": [] } } })),
        "bar/right"
    );
}

#[test]
fn every_bar_a_pill_can_go_on() {
    let all_bars = |config: serde_json::Value| rows::all_bars(config.as_object().unwrap());
    let bar_paths = |config| all_bars(config).into_iter().map(|bar| bar.path).collect::<Vec<_>>();
    assert_eq!(bar_paths(json!({})), ["bar"]);
    assert_eq!(bar_paths(json!({ "bar": { "side": { "left": {} } } })), ["bar/side/left"]);
    let config = json!({
        "bar": { "left": [], "bottom": {}, "side": { "right": {} } },
        "monitors": { "A": { "right": [] }, "B": { "barEdge": "bottom" }, "C": false },
        "modes": { "game": {}, "film": { "bar": false } },
    });
    assert_eq!(bar_paths(config), ["bar", "bar/bottom", "bar/side/right", "monitors/A", "modes/game/bar"]);
    // The settings read these fields.
    let sent_bar = json!(all_bars(json!({ "bar": { "left": [] } }))[0]);
    let sent_fields: Vec<_> = sent_bar.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(sent_fields, ["path", "screen", "mode", "edge", "rows"]);
    let bars = all_bars(json!({ "bar": { "top": {} }, "monitors": { "side": { "side": { "left": {} } } } }));
    assert_eq!((bars[0].edge, bars[0].rows), ("top", ["left", "center", "right"]));
    assert_eq!((bars[1].edge, bars[1].rows), ("left", ["top", "middle", "bottom"]));
    assert_eq!(bars[1].screen.as_deref(), Some("side"));
}
