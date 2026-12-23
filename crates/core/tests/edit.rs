//! Tests that one value at a time can be changed in the user's config, and that the rest stays as it was
//! written.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{Object, config, edit, text};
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

fn members(src: &str, key: &str, changes: Json) -> String {
    edit::members(src, key, &object(changes)).unwrap()
}

/// Asserts that `got` is `CONFIG` with these replacements. Each is the old text and the new one.
fn is(got: &str, change: &[(&str, &str)]) {
    let want = change.iter().fold(CONFIG.to_owned(), |text, (from, to)| {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    });
    assert_eq!(got, want);
}

#[test]
fn one_entry_is_changed_and_the_rest_stays() {
    let c = |key, changes| members(CONFIG, key, changes);
    is(&c("look", json!({ "radius": 8 })), &[("\"radius\": 5", "\"radius\": 8")]);
    is(&c("look", json!({ "opacity": 90.0 })), &[("\"boxGap\": 4", "\"boxGap\": 4, \"opacity\": 90")]);
    is(&c("look", json!({ "radius": null })), &[("        // corners\n        \"radius\": 5,\n", "")]);
    is(&c("look", json!({ "boxGap": null })), &[("\"radius\": 5,\n        \"boxGap\": 4", "\"radius\": 5")]);
    is(&c("fonts", json!({ "bar": null })), &[("\"bar\": \"Hurmit Nerd Font\", ", "")]);
    is(&c("fonts", json!({ "desktop": null })), &[(", \"desktop\": \"Inter\"", "")]);
    is(&c("themeApps", json!({ "zen": null })), &[("\"kitty\": true, \"zen\": false,", "\"kitty\": true,")]);
    is(&c("look", json!({ "nope": null })), &[]);
    is(
        &c("automations", json!({ "x": 1 })),
        &[("{\n    \"look\"", "{\n    \"automations\": { \"x\": 1 },\n    \"look\"")],
    );
    let all = "    \"fonts\": { \"bar\": \"Hurmit Nerd Font\", \"desktop\": \"Inter\" },\n";
    is(&c("fonts", json!({ "bar": null, "desktop": null })), &[(all, "")]);
    assert_eq!(
        members("{ \"a\": { \"b\": true } }", "a", json!({ "c": false })),
        "{ \"a\": { \"b\": true, \"c\": false } }"
    );
    let only = "// mine\n{\n    \"units\": { \"temperature\": \"celsius\" }\n}\n";
    assert_eq!(members(only, "units", json!({ "temperature": null })), "// mine\n{\n}\n");
}

#[test]
fn a_whole_value_is_set_and_taken_out() {
    let set = |src: &str, key: &str, value: Json| edit::value(src, key, Some(&value)).unwrap();
    let theme = set(edit::NEW, "theme", json!("nord/dark"));
    assert!(theme.ends_with("{\n    \"theme\": \"nord/dark\"\n}\n"));
    assert_eq!(set(&theme, "theme", json!("x")), theme.replace("nord/dark", "x"));
    assert_eq!(edit::value(&theme, "theme", None).unwrap(), edit::NEW);
    let give = set(edit::NEW, "giveWay", json!(["a", "b"]));
    assert!(give.contains("\"giveWay\": [\"a\", \"b\"]"));
    let rows = set(edit::NEW, "x", json!([{ "b": 1, "a": { "c": [] } }, { "d": {} }]));
    let lines = "\"x\": [\n        { \"b\": 1, \"a\": { \"c\": [] } },\n        { \"d\": {} }\n    ]";
    assert!(rows.contains(lines), "a line each, in their order: {rows}");
    assert_eq!(edit::value(CONFIG, "nope", None).as_deref(), Some(CONFIG));
}

#[test]
fn whats_like_it_isnt_it() {
    let src = "{ // \"theme\": \"no\", and a { and a \" too\n  \"a\": \"\\\"theme\\\": {\", \"b\": { \"theme\": 1 },\n  \"theme\": 2, // two\n}\n";
    assert_eq!(
        edit::value(src, "theme", Some(&json!(3))).unwrap(),
        src.replace("\"theme\": 2", "\"theme\": 3")
    );
    let gone = edit::value(src, "theme", None).unwrap();
    assert_eq!(text::read(&gone).unwrap(), json!({ "a": "\"theme\": {", "b": { "theme": 1 } }));
    let odd = "{\"å\":\"ö\", \"theme\" : [1,2] }";
    assert_eq!(edit::value(odd, "theme", Some(&json!(null))).unwrap(), "{\"å\":\"ö\" }");
    assert_eq!(edit::value(odd, "å", Some(&json!("日本"))).unwrap(), "{\"å\":\"日本\", \"theme\" : [1,2] }");
}

#[test]
fn a_broken_file_is_left_alone() {
    for bad in ["", "{", "[]", "{ \"a\": }", "{ \"a\": 1 \"b\": 2 }", "{ \"a\": \"x }", "// only a comment"] {
        assert_eq!(edit::value(bad, "a", Some(&json!(1))), None, "{bad}");
        assert_eq!(edit::members(bad, "a", &object(json!({ "b": 1 }))), None, "{bad}");
        assert_eq!(edit::pill(bad, "{}", "a", None, &object(json!({ "b": 1 }))), None, "{bad}");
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

fn pill(src: &str, name: &str, changes: Json) -> Option<String> {
    edit::pill(src, DEFAULTS, name, None, &object(changes))
}

#[test]
fn a_pills_settings_wherever_its_named() {
    let with = "{ \"weather\": { \"x\": \"y\" } }";
    let want = BAR.replace("[\"weather\"", &format!("[{with}"));
    assert_eq!(pill(BAR, "weather", json!({ "x": "y" })).unwrap(), want, "a comment isn't it");
    let want = BAR
        .replace("\"b\": 2", "\"b\": 3")
        .replace("\"right\": [\"clock\"]", "\"right\": [{ \"clock\": { \"b\": 3 } }]");
    assert_eq!(pill(BAR, "clock", json!({ "b": 3 })).unwrap(), want);
    let want = BAR.replace("{ \"clock\": { \"a\": 1, \"b\": 2 } }", "\"clock\"");
    assert_eq!(
        pill(BAR, "clock", json!({ "a": null, "b": null })).unwrap(),
        want,
        "none left: its name again"
    );
    let want = "{\n    \"bar\": { \"right\": [{ \"clock\": { \"a\": 1 } }, \"weather\"] }\n}\n";
    assert_eq!(
        pill("{\n}\n", "clock", json!({ "a": 1 })).unwrap(),
        want,
        "no rows of one's own: the defaults' first"
    );
    assert_eq!((pill(BAR, "mail", json!({ "a": 1 })), pill(BAR, "box", json!({ "a": 1 }))), (None, None));
}

#[test]
fn only_the_entry_that_was_meant() {
    let src = r#"{ "bar": { "left": [
        { "lock": {
            "key": "num",   // the one on the left
            "yields": true
        } },
        { "lock": { "key": "caps" } }, "lock"
    ] } }"#;
    let set =
        |only: Json, changes: Json| edit::pill(src, DEFAULTS, "lock", Some(&object(only)), &object(changes));
    let got = set(json!({ "key": "num" }), json!({ "wide": true })).unwrap();
    assert_eq!(
        got,
        src.replace("\"yields\": true", "\"yields\": true, \"wide\": true"),
        "its comment is still there"
    );
    assert_eq!(set(json!({ "key": "caps" }), json!({ "key": "x" })).unwrap(), src.replace("caps", "x"));
    assert_eq!(
        set(json!({}), json!({ "key": "x" })).unwrap(),
        src.replace("\"lock\"\n", "{ \"lock\": { \"key\": \"x\" } }\n")
    );
    assert_eq!(set(json!({ "key": "other" }), json!({ "a": 1 })), None);
}

/// Returns `src` with a pill added last in a row. The default config has a bar and a mode.
fn added(src: &str, row: &str) -> Option<String> {
    let defaults =
        r#"{ "bar": { "left": ["clock"], "right": ["power"] }, "modes": { "game": { "open": "steam" } } }"#;
    let mut now = text_to_object(defaults);
    now.extend(text_to_object(src));
    edit::add(src, defaults, &now, &row.split('/').collect::<Vec<_>>(), "sky")
}

fn text_to_object(src: &str) -> Object {
    ostrobar_core::config::object(src).unwrap()
}

#[test]
fn a_pill_is_put_last_in_a_row() {
    let is = |src: &str, row: &str, want: &str| {
        assert_eq!(added(src, row).as_deref(), Some(want), "{row} of {src}")
    };
    is(r#"{ "bar": { "left": ["a", "b"] } }"#, "bar/left", r#"{ "bar": { "left": ["a", "b", "sky"] } }"#);
    is(r#"{ "bar": { "left": [] } }"#, "bar/left", r#"{ "bar": { "left": ["sky"] } }"#);
    is(r#"{ "bar": { "left": ["a"] } }"#, "bar/right", r#"{ "bar": { "left": ["a"], "right": ["sky"] } }"#);
    // Each entry has its own line, and the comment after the last one stays with that entry.
    is(
        "{ \"bar\": { \"left\": [\n    \"a\",\n    { \"box\": [\"b\"] } // both\n] } }",
        "bar/left",
        "{ \"bar\": { \"left\": [\n    \"a\",\n    { \"box\": [\"b\"] }, // both\n    \"sky\"\n] } }",
    );
    is(
        r#"{ "bar": { "side": { "left": { "top": ["a"] } } } }"#,
        "bar/side/left/middle",
        r#"{ "bar": { "side": { "left": { "top": ["a"], "middle": ["sky"] } } } }"#,
    );
}

#[test]
fn rows_of_the_defaults_are_the_users_first() {
    let config = |src: &str, row: &str| Json::Object(text_to_object(&added(src, row).unwrap()));
    assert_eq!(
        config("{\n}\n", "bar/right"),
        json!({ "bar": { "left": ["clock"], "right": ["power", "sky"] } })
    );
    assert_eq!(
        config("{\n}\n", "modes/game/bar/left"),
        json!({ "modes": { "game": { "open": "steam", "bar": { "left": ["sky"] } } } })
    );
}

#[test]
fn no_pill_where_there_s_no_row() {
    assert_eq!(added(r#"{ "bar": { "left": false } }"#, "bar/left"), None);
    assert_eq!(added("{\n}\n", "modes/film/bar/left"), None);
    assert_eq!(added("{\n}\n", "monitors/DP-1/left"), None);
}

#[test]
fn one_of_several_moves_and_goes() {
    let src = r#"{
    "monitors": { "DP-1": { "right": [{ "button": { "id": "a", "on": "x" } }] } },
    // mine
    "bar": {
        // my scripts
        "left": [
            // the first
            { "button": { "id": "a", "on": "x", "yields": true } }, // best
            { "mine": [{ "button": { "id": "b" } }] }
        ],
        "right": ["clock"]
    },
    "modes": { "game": { "apps": ["button"], "bar": { "left": [{ "button": { "id": "a", "on": "x" } }] } } }
}"#;
    let own = |own: Json| own.as_object().unwrap().clone();
    let (a, b) = (own(json!({ "id": "a", "on": "x" })), own(json!({ "id": "b" })));
    let read = |text: &str| Json::Object(config::object(text).unwrap());
    let (less, was) = edit::remove_entry(src, "button", &a, Some("bar/left")).unwrap();
    assert_eq!(was, json!({ "button": { "id": "a", "on": "x", "yields": true } }), "as it was");
    for comment in ["// mine", "// my scripts", "// the first", "// best"] {
        assert!(less.contains(comment), "{comment}: {less}");
    }
    let mut left = read(src);
    left["bar"]["left"] = json!([{ "mine": [{ "button": { "id": "b" } }] }]);
    assert_eq!(read(&less), left, "it stays elsewhere");
    let moved = edit::add_entry(&less, "{}", &own(read(src)), &["bar", "right"], &was).unwrap();
    assert_eq!(read(&moved)["bar"]["right"], json!(["clock", was]));
    // A box is removed together with its last pill, but a row stays.
    let (none, _) = edit::remove_entry(&less, "button", &b, None).unwrap();
    assert_eq!(read(&none)["bar"], json!({ "left": [], "right": ["clock"] }));
    let (nowhere, _) = edit::remove_entry(src, "button", &a, None).unwrap();
    assert!(!nowhere.contains(r#""id": "a""#) && nowhere.contains(r#""apps": ["button"]"#));
    assert_eq!(edit::remove_entry(src, "button", &own(json!({ "id": "z" })), None), None, "not there");
    // The settings are changed everywhere the entry is.
    let changed = edit::pill(src, "{}", "button", Some(&a), &own(json!({ "on": "yy" }))).unwrap();
    assert_eq!(changed.matches(r#""on": "yy""#).count(), 3, "{changed}");
    assert_eq!(read(&changed)["modes"]["game"]["apps"], json!(["button"]));
}
