//! Tests that one value at a time can be changed in the user's config, and that the rest stays as it was
//! written.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{Object, config, edit, json_text};
use serde_json::{Value as Json, json};

const CONFIG: &str = r#"// mine
{
    "look": {
        // corners
        "radius": 5,
        "boxGap": 4
    },
    "fonts": { "bar": "Hurmit Nerd Font", "desktop": "Inter" },
    "themeApps": {
        "kitty": true, "zen": false,
        "mpv": true
    }
}
"#;

fn object(value: Json) -> Object {
    value.as_object().cloned().unwrap()
}

fn change_object(src: &str, key: &str, changes: Json) -> String {
    edit::change_object(src, key, &object(changes)).unwrap()
}

/// Asserts that `edited_text` is `CONFIG` with these replacements. Each is the old text and the new one.
fn assert_changed(edited_text: &str, replacements: &[(&str, &str)]) {
    let expected = replacements.iter().fold(CONFIG.to_owned(), |text, (from, to)| {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    });
    assert_eq!(edited_text, expected);
}

#[test]
fn one_entry_is_changed_and_the_rest_stays() {
    let change = |key, changes| change_object(CONFIG, key, changes);
    assert_changed(&change("look", json!({ "radius": 8 })), &[("\"radius\": 5", "\"radius\": 8")]);
    assert_changed(
        &change("look", json!({ "opacity": 90.0 })),
        &[("\"boxGap\": 4", "\"boxGap\": 4, \"opacity\": 90")],
    );
    assert_changed(
        &change("look", json!({ "radius": null })),
        &[("        // corners\n        \"radius\": 5,\n", "")],
    );
    assert_changed(
        &change("look", json!({ "boxGap": null })),
        &[("\"radius\": 5,\n        \"boxGap\": 4", "\"radius\": 5")],
    );
    assert_changed(&change("fonts", json!({ "bar": null })), &[("\"bar\": \"Hurmit Nerd Font\", ", "")]);
    assert_changed(&change("fonts", json!({ "desktop": null })), &[(", \"desktop\": \"Inter\"", "")]);
    assert_changed(
        &change("themeApps", json!({ "zen": null })),
        &[("\"kitty\": true, \"zen\": false,", "\"kitty\": true,")],
    );
    assert_changed(&change("look", json!({ "nope": null })), &[]);
    assert_changed(
        &change("automations", json!({ "x": 1 })),
        &[("{\n    \"look\"", "{\n    \"automations\": { \"x\": 1 },\n    \"look\"")],
    );
    let fonts_line = "    \"fonts\": { \"bar\": \"Hurmit Nerd Font\", \"desktop\": \"Inter\" },\n";
    assert_changed(&change("fonts", json!({ "bar": null, "desktop": null })), &[(fonts_line, "")]);
    assert_eq!(
        change_object("{ \"a\": { \"b\": true } }", "a", json!({ "c": false })),
        "{ \"a\": { \"b\": true, \"c\": false } }"
    );
    let one_setting = "// mine\n{\n    \"units\": { \"temperature\": \"celsius\" }\n}\n";
    assert_eq!(change_object(one_setting, "units", json!({ "temperature": null })), "// mine\n{\n}\n");
}

#[test]
fn a_whole_value_is_set_and_taken_out() {
    let set = |src: &str, key: &str, value: Json| edit::set_value(src, key, Some(&value)).unwrap();
    let theme = set(edit::NEW_CONFIG_TEXT, "theme", json!("nord/dark"));
    assert!(theme.ends_with("{\n    \"theme\": \"nord/dark\"\n}\n"));
    assert_eq!(set(&theme, "theme", json!("x")), theme.replace("nord/dark", "x"));
    assert_eq!(edit::set_value(&theme, "theme", None).unwrap(), edit::NEW_CONFIG_TEXT);
    let give_way = set(edit::NEW_CONFIG_TEXT, "giveWay", json!(["a", "b"]));
    assert!(give_way.contains("\"giveWay\": [\"a\", \"b\"]"));
    let rows = set(edit::NEW_CONFIG_TEXT, "x", json!([{ "b": 1, "a": { "c": [] } }, { "d": {} }]));
    let row_lines = "\"x\": [\n        { \"b\": 1, \"a\": { \"c\": [] } },\n        { \"d\": {} }\n    ]";
    assert!(rows.contains(row_lines), "a line each, in their order: {rows}");
    assert_eq!(edit::set_value(CONFIG, "nope", None).as_deref(), Some(CONFIG));
}

#[test]
fn a_similar_text_isnt_changed() {
    let src = "{ // \"theme\": \"no\", and a { and a \" too\n  \"a\": \"\\\"theme\\\": {\", \"b\": { \"theme\": 1 },\n  \"theme\": 2, // two\n}\n";
    assert_eq!(
        edit::set_value(src, "theme", Some(&json!(3))).unwrap(),
        src.replace("\"theme\": 2", "\"theme\": 3")
    );
    let without_theme = edit::set_value(src, "theme", None).unwrap();
    assert_eq!(
        json_text::read_json(&without_theme).unwrap(),
        json!({ "a": "\"theme\": {", "b": { "theme": 1 } })
    );
    let unusual_text = "{\"å\":\"ö\", \"theme\" : [1,2] }";
    assert_eq!(edit::set_value(unusual_text, "theme", Some(&json!(null))).unwrap(), "{\"å\":\"ö\" }");
    assert_eq!(
        edit::set_value(unusual_text, "å", Some(&json!("日本"))).unwrap(),
        "{\"å\":\"日本\", \"theme\" : [1,2] }"
    );
}

#[test]
fn a_broken_file_is_left_alone() {
    for broken_text in
        ["", "{", "[]", "{ \"a\": }", "{ \"a\": 1 \"b\": 2 }", "{ \"a\": \"x }", "// only a comment"]
    {
        assert_eq!(edit::set_value(broken_text, "a", Some(&json!(1))), None, "{broken_text}");
        assert_eq!(edit::change_object(broken_text, "a", &object(json!({ "b": 1 }))), None, "{broken_text}");
        assert_eq!(
            edit::change_pill(broken_text, "{}", "a", None, &object(json!({ "b": 1 }))),
            None,
            "{broken_text}"
        );
    }
}

const DEFAULTS: &str = "// shipped\n{ \"bar\": { \"right\": [\"clock\", \"weather\"] } } // \"bar\"\n";
const BAR: &str = r#"{
    // "weather" in a comment stays
    "bar": { "left": ["weather", { "box": [{ "clock": { "a": 1, "b": 2 } }, "sound"] }] },
    "monitors": { "DP-1": { "right": ["clock"] } },
    "services": ["weather"]
}
"#;

fn change_pill(src: &str, name: &str, changes: Json) -> Option<String> {
    edit::change_pill(src, DEFAULTS, name, None, &object(changes))
}

#[test]
fn a_pills_settings_change_wherever_its_named() {
    let new_entry = "{ \"weather\": { \"x\": \"y\" } }";
    let expected = BAR.replace("[\"weather\"", &format!("[{new_entry}"));
    assert_eq!(change_pill(BAR, "weather", json!({ "x": "y" })).unwrap(), expected, "a comment isn't it");
    let expected = BAR
        .replace("\"b\": 2", "\"b\": 3")
        .replace("\"right\": [\"clock\"]", "\"right\": [{ \"clock\": { \"b\": 3 } }]");
    assert_eq!(change_pill(BAR, "clock", json!({ "b": 3 })).unwrap(), expected);
    let expected = BAR.replace("{ \"clock\": { \"a\": 1, \"b\": 2 } }", "\"clock\"");
    assert_eq!(
        change_pill(BAR, "clock", json!({ "a": null, "b": null })).unwrap(),
        expected,
        "none left: its name again"
    );
    let expected = "{\n    \"bar\": { \"right\": [{ \"clock\": { \"a\": 1 } }, \"weather\"] }\n}\n";
    assert_eq!(
        change_pill("{\n}\n", "clock", json!({ "a": 1 })).unwrap(),
        expected,
        "no rows of one's own: the defaults' first"
    );
    assert_eq!(
        (change_pill(BAR, "mail", json!({ "a": 1 })), change_pill(BAR, "box", json!({ "a": 1 }))),
        (None, None)
    );
}

#[test]
fn only_the_wanted_entry_is_changed() {
    let src = r#"{ "bar": { "left": [
        { "lock": {
            "key": "num",   // the one on the left
            "hiddenByCards": true
        } },
        { "lock": { "key": "caps" } }, "lock"
    ] } }"#;
    let change_lock = |wanted_settings: Json, changes: Json| {
        edit::change_pill(src, DEFAULTS, "lock", Some(&object(wanted_settings)), &object(changes))
    };
    let edited_text = change_lock(json!({ "key": "num" }), json!({ "wide": true })).unwrap();
    assert_eq!(
        edited_text,
        src.replace("\"hiddenByCards\": true", "\"hiddenByCards\": true, \"wide\": true"),
        "its comment is still there"
    );
    assert_eq!(
        change_lock(json!({ "key": "caps" }), json!({ "key": "x" })).unwrap(),
        src.replace("caps", "x")
    );
    assert_eq!(
        change_lock(json!({}), json!({ "key": "x" })).unwrap(),
        src.replace("\"lock\"\n", "{ \"lock\": { \"key\": \"x\" } }\n")
    );
    assert_eq!(change_lock(json!({ "key": "other" }), json!({ "a": 1 })), None);
}

/// Returns `src` with a pill added last in a row. The default config has a bar and a mode.
fn with_pill_added(src: &str, row: &str) -> Option<String> {
    let defaults = r#"{ "bar": { "left": ["clock"], "right": ["power"] }, "modes": { "game": { "startCommand": "steam" } } }"#;
    let mut all_settings = text_to_object(defaults);
    all_settings.extend(text_to_object(src));
    edit::add_pill(src, defaults, &all_settings, &row.split('/').collect::<Vec<_>>(), "sky")
}

fn text_to_object(src: &str) -> Object {
    ostrobar_core::config::read_object(src).unwrap()
}

#[test]
fn a_pill_is_put_last_in_a_row() {
    let assert_added = |src: &str, row: &str, expected: &str| {
        assert_eq!(with_pill_added(src, row).as_deref(), Some(expected), "{row} of {src}")
    };
    assert_added(
        r#"{ "bar": { "left": ["a", "b"] } }"#,
        "bar/left",
        r#"{ "bar": { "left": ["a", "b", "sky"] } }"#,
    );
    assert_added(r#"{ "bar": { "left": [] } }"#, "bar/left", r#"{ "bar": { "left": ["sky"] } }"#);
    assert_added(
        r#"{ "bar": { "left": ["a"] } }"#,
        "bar/right",
        r#"{ "bar": { "left": ["a"], "right": ["sky"] } }"#,
    );
    // Each entry has its own line, and the comment after the last one stays with that entry.
    assert_added(
        "{ \"bar\": { \"left\": [\n    \"a\",\n    { \"box\": [\"b\"] } // both\n] } }",
        "bar/left",
        "{ \"bar\": { \"left\": [\n    \"a\",\n    { \"box\": [\"b\"] }, // both\n    \"sky\"\n] } }",
    );
    assert_added(
        r#"{ "bar": { "side": { "left": { "top": ["a"] } } } }"#,
        "bar/side/left/middle",
        r#"{ "bar": { "side": { "left": { "top": ["a"], "middle": ["sky"] } } } }"#,
    );
}

#[test]
fn rows_of_the_defaults_are_the_users_first() {
    let config_after =
        |src: &str, row: &str| Json::Object(text_to_object(&with_pill_added(src, row).unwrap()));
    assert_eq!(
        config_after("{\n}\n", "bar/right"),
        json!({ "bar": { "left": ["clock"], "right": ["power", "sky"] } })
    );
    assert_eq!(
        config_after("{\n}\n", "modes/game/bar/left"),
        json!({ "modes": { "game": { "startCommand": "steam", "bar": { "left": ["sky"] } } } })
    );
}

#[test]
fn no_pill_where_there_s_no_row() {
    assert_eq!(with_pill_added(r#"{ "bar": { "left": false } }"#, "bar/left"), None);
    assert_eq!(with_pill_added("{\n}\n", "modes/film/bar/left"), None);
    assert_eq!(with_pill_added("{\n}\n", "monitors/DP-1/left"), None);
}

#[test]
fn one_of_several_entries_is_moved_and_removed() {
    let src = r#"{
    "monitors": { "DP-1": { "right": [{ "button": { "id": "a", "on": "x" } }] } },
    // mine
    "bar": {
        // my scripts
        "left": [
            // the first
            { "button": { "id": "a", "on": "x", "hiddenByCards": true } }, // best
            { "mine": [{ "button": { "id": "b" } }] }
        ],
        "right": ["clock"]
    },
    "modes": { "game": { "apps": ["button"], "bar": { "left": [{ "button": { "id": "a", "on": "x" } }] } } }
}"#;
    let object = |value: Json| value.as_object().unwrap().clone();
    let (settings_a, settings_b) = (object(json!({ "id": "a", "on": "x" })), object(json!({ "id": "b" })));
    let read_config = |text: &str| Json::Object(config::read_object(text).unwrap());
    let (remaining_text, removed_entry) =
        edit::remove_entry(src, "button", &settings_a, Some("bar/left")).unwrap();
    assert_eq!(
        removed_entry,
        json!({ "button": { "id": "a", "on": "x", "hiddenByCards": true } }),
        "as it was"
    );
    for comment in ["// mine", "// my scripts", "// the first", "// best"] {
        assert!(remaining_text.contains(comment), "{comment}: {remaining_text}");
    }
    let mut expected = read_config(src);
    expected["bar"]["left"] = json!([{ "mine": [{ "button": { "id": "b" } }] }]);
    assert_eq!(read_config(&remaining_text), expected, "it stays elsewhere");
    let moved_text =
        edit::add_entry(&remaining_text, "{}", &object(read_config(src)), &["bar", "right"], &removed_entry)
            .unwrap();
    assert_eq!(read_config(&moved_text)["bar"]["right"], json!(["clock", removed_entry]));
    // A box is removed together with its last pill, but a row stays.
    let (empty_row_text, _) = edit::remove_entry(&remaining_text, "button", &settings_b, None).unwrap();
    assert_eq!(read_config(&empty_row_text)["bar"], json!({ "left": [], "right": ["clock"] }));
    let (without_button, _) = edit::remove_entry(src, "button", &settings_a, None).unwrap();
    assert!(!without_button.contains(r#""id": "a""#) && without_button.contains(r#""apps": ["button"]"#));
    assert_eq!(edit::remove_entry(src, "button", &object(json!({ "id": "z" })), None), None, "not there");
    // The settings are changed everywhere the entry is.
    let changed_text =
        edit::change_pill(src, "{}", "button", Some(&settings_a), &object(json!({ "on": "yy" }))).unwrap();
    assert_eq!(changed_text.matches(r#""on": "yy""#).count(), 3, "{changed_text}");
    assert_eq!(read_config(&changed_text)["modes"]["game"]["apps"], json!(["button"]));
}
