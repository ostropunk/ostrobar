//! Tests the bar's rows when pills are added or removed.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{Object, edit, rows, text};
use serde_json::{Value as Json, json};

const KNOWN: [&str; 10] =
    ["workspaces", "music", "cava", "clock", "calendar", "mail", "sound", "network", "settings", "power"];

fn names(all: &[&str]) -> rows::Names {
    all.iter().map(|name| (*name).to_owned()).collect()
}

fn object(value: Json) -> Object {
    value.as_object().cloned().unwrap()
}

fn default() -> Object {
    object(json!({
        "left": ["workspaces", { "music": ["cava", "music"] }],
        "center": [{ "clock": ["calendar", "clock"], "anchor": true }, "mail"],
        "right": [{ "connections": ["sound", "network"] }, { "session": ["settings", "power"] }],
    }))
}

fn with(bar: Json, chosen: &[&str]) -> Json {
    Json::Object(rows::with(&object(bar), &default(), &names(chosen), &names(&KNOWN)))
}

#[test]
fn pills_are_found_wherever_they_are() {
    let bar = json!({ "top": { "left": [{ "clock": ["mail"] }] }, "side": { "right": { "top": [{ "sound": { "power": 1 } }, "nope"] } } });
    assert_eq!(rows::names(&bar, &names(&KNOWN)), names(&["mail", "sound"]), "a box's name isn't a pill");
}

#[test]
fn those_taken_off_go_and_the_rest_stays() {
    let bar = json!({ "left": ["mine", { "clock": ["calendar", "clock"], "grow": "left" }], "right": [{ "sound": { "level": false } }, { "x": ["mail"] }] });
    assert_eq!(
        with(bar, &["clock", "sound"]),
        json!({ "left": ["mine", { "clock": ["clock"], "grow": "left" }], "right": [{ "sound": { "level": false } }] }),
        "one that isn't known is the user's own"
    );
}

#[test]
fn new_ones_go_where_the_default_bar_has_them() {
    // The pill goes into its box, in the same order as on the default bar.
    let bar = json!({ "center": [{ "clock": ["clock"] }], "right": ["network", { "session": ["power"] }] });
    assert_eq!(
        with(bar, &["clock", "calendar", "mail", "network", "power", "settings", "sound", "workspaces"]),
        json!({
            "center": [{ "clock": ["calendar", "clock"] }, "mail"],
            "right": ["network", { "connections": ["sound"] }, { "session": ["settings", "power"] }],
            "left": ["workspaces"],
        })
    );
    // A pill of the user's own goes before ⚙ and ⏻.
    let known = names(&[&KNOWN[..], &["mine"]].concat());
    let bar = object(json!({ "right": ["sound", "settings"] }));
    let bar = rows::with(&bar, &default(), &names(&["sound", "settings", "mine"]), &known);
    assert_eq!(Json::Object(bar), json!({ "right": ["sound", "mine", "settings"] }));
    // If one of the pills that are last on the default bar is somewhere else in the row, that makes no
    // difference.
    let bar = object(json!({ "right": ["power", "sound", "settings"] }));
    let bar = rows::with(&bar, &default(), &names(&["power", "sound", "settings", "mine"]), &known);
    assert_eq!(Json::Object(bar), json!({ "right": ["power", "sound", "mine", "settings"] }));
    // Pills that share a box with the pill on the default bar aren't added if they aren't known.
    let bar = rows::with(&Object::new(), &default(), &names(&["power"]), &names(&["power"]));
    assert_eq!(Json::Object(bar), json!({ "right": [{ "session": ["power"] }] }));
    // With no pills chosen and no rows, nothing is added. With all pills chosen, the result is the default
    // bar.
    assert_eq!(with(json!({}), &[]), json!({}));
    assert_eq!(with(json!({}), &KNOWN), Json::Object(default()));
}

#[test]
fn rows_on_edges_of_their_own() {
    let bar =
        json!({ "bottom": { "left": ["clock"], "width": "wide" }, "side": { "left": { "top": ["mail"] } } });
    assert_eq!(
        with(bar, &["clock", "sound"]),
        json!({ "bottom": { "left": ["clock"], "width": "wide", "right": [{ "connections": ["sound"] }] }, "side": { "left": { "top": [] } } })
    );
    assert_eq!(
        with(json!({ "side": { "right": { "top": ["clock"] } } }), &["clock", "power"]),
        json!({ "side": { "right": { "top": ["clock"], "bottom": [{ "session": ["power"] }] } } })
    );
}

#[test]
fn the_rows_are_written_on_lines_of_their_own() {
    let src = "// mine\n{\n    // the theme\n    \"theme\": \"nord/dark\"\n}\n";
    let bar = object(
        json!({ "left": ["clock", { "x": ["mail"], "grow": "left" }], "right": [], "top": { "left": ["sound"] } }),
    );
    let new = edit::rows(src, "bar", &bar).unwrap();
    assert_eq!(
        new,
        "// mine\n{\n    \"bar\": {\n        \"left\": [\n            \"clock\",\n            { \"x\": [\"mail\"], \"grow\": \"left\" }\n        ],\n        \
         \"right\": [],\n        \"top\": {\n            \"left\": [\n                \"sound\"\n            ]\n        }\n    },\n    \
         // the theme\n    \"theme\": \"nord/dark\"\n}\n"
    );
    assert_eq!(text::read(&new).unwrap()["bar"], Json::Object(bar));
}

#[test]
fn where_one_of_several_is() {
    let config = object(json!({
        "bar": { "left": [{ "button": { "id": "a" } }, { "mine": ["clock", { "button": { "id": "b" } }] }], "right": ["button"] },
        "monitors": { "DP-1": { "top": { "right": [{ "button": { "id": "a", "yields": true } }] } } },
    }));
    let at = |id: Json| rows::places(&config, "button", &object(id));
    assert_eq!(at(json!({ "id": "a" })), ["bar/left", "monitors/DP-1/top/right"]);
    assert_eq!(at(json!({ "id": "b" })), ["bar/left"]);
    assert_eq!(at(json!({})), ["bar/right"]);
    assert!(at(json!({ "id": "c" })).is_empty());
}

#[test]
fn where_a_new_pill_goes() {
    let usual = |config: serde_json::Value| rows::usual(config.as_object().unwrap());
    assert_eq!(usual(json!({})), "bar/right");
    assert_eq!(usual(json!({ "bar": { "left": [], "bottom": {} } })), "bar/right");
    assert_eq!(usual(json!({ "bar": { "bottom": { "left": [] } } })), "bar/bottom/right");
    assert_eq!(usual(json!({ "bar": { "side": { "left": {} } } })), "bar/side/left/bottom");
    assert_eq!(usual(json!({ "bar": { "top": 1 }, "monitors": { "A": { "left": [] } } })), "bar/right");
}

#[test]
fn every_bar_a_pill_can_go_on() {
    let whole = |config: serde_json::Value| rows::bars(config.as_object().unwrap());
    let bars = |config| whole(config).into_iter().map(|bar| bar.at).collect::<Vec<_>>();
    assert_eq!(bars(json!({})), ["bar"]);
    assert_eq!(bars(json!({ "bar": { "side": { "left": {} } } })), ["bar/side/left"]);
    let all = json!({
        "bar": { "left": [], "bottom": {}, "side": { "right": {} } },
        "monitors": { "A": { "right": [] }, "B": { "barEdge": "bottom" }, "C": false },
        "modes": { "game": {}, "film": { "bar": false } },
    });
    assert_eq!(bars(all), ["bar", "bar/bottom", "bar/side/right", "monitors/A", "modes/game/bar"]);
    let its = whole(json!({ "bar": { "top": {} }, "monitors": { "side": { "side": { "left": {} } } } }));
    assert_eq!((its[0].edge, its[0].rows), ("top", ["left", "center", "right"]));
    assert_eq!((its[1].edge, its[1].rows), ("left", ["top", "middle", "bottom"]));
    assert_eq!(its[1].screen.as_deref(), Some("side"));
}
