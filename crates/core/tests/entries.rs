//! Tests the mistakes that are found in the pills' entries, and the fixes for them.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    config,
    entries::{self, Fix},
    folders::Folders,
    problem::Problem,
    setup::Setup,
};
use serde_json::{Value as Json, json};
use std::{env, fs, path::Path, path::PathBuf};

/// Returns the setup with this config, and its home folder.
fn setup(name: &str, text: &str) -> (Setup, PathBuf) {
    let home = env::temp_dir().join(format!("ostrobar-entries-{name}-{}", std::process::id()));
    fs::create_dir_all(home.join(".config/ostrobar")).unwrap();
    fs::write(home.join(".config/ostrobar/config.json"), text).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let at = home.clone();
    let folders =
        Folders::new(shipped, PathBuf::new(), move |name| (name == "HOME").then(|| at.display().to_string()));
    (Setup::read(folders.unwrap()), home)
}

fn found(name: &str, text: &str) -> (Setup, Vec<Problem>) {
    let (setup, home) = setup(name, text);
    let all = entries::problems(&setup);
    fs::remove_dir_all(home).unwrap();
    (setup, all)
}

/// Returns the key and the line of each problem, and how many fixes it has.
fn said(all: &[Problem]) -> Vec<(&str, Option<usize>, usize)> {
    all.iter().map(|one| (one.key, one.line, one.fixes.len())).collect()
}

fn put_right(setup: &Setup, text: &str, fix: &Fix) -> (String, Json) {
    let new = fix.apply(text, "{}", setup.config.data()).unwrap();
    let read = Json::Object(config::object(&new).unwrap());
    (new, read)
}

#[test]
fn all_is_well() {
    let text = r#"{ "bar": {
        "left": ["workspaces", { "button": { "id": "a", "on": "x", "yields": true } }, { "button": { "id": "b" } }],
        "right": [{ "box": [{ "clock": { "sideText": true, "dateTime": { "clock": "12h" }, "units": {}, "optional": true } }], "grow": true }]
    } }"#;
    assert!(said(&found("well", text).1).is_empty());
    assert!(said(&found("nothing", "{}").1).is_empty());
}

#[test]
fn a_name_that_is_misspelled() {
    let text = r#"{ "bar": { "left": [
        // the lamp
        { "button": { "id": "a", "chek": "true", "on": "x" } },
        { "button": { "id": "b", "somethingElse": 1 } }
    ] } }"#;
    let (setup, all) = found("misspelled", text);
    assert_eq!(said(&all), [("problem.entry_unknown", Some(3), 1), ("problem.entry_unknown", Some(4), 0)]);
    let (new, read) = put_right(&setup, text, &all[0].fixes[0]);
    assert_eq!(new, text.replace("chek", "check"), "nothing else is touched");
    assert_eq!(read["bar"]["left"][0], json!({ "button": { "id": "a", "check": "true", "on": "x" } }));
}

#[test]
fn ids() {
    let text = r#"{ "bar": { "left": [
        { "button": { "id": "1", "on": "x" } },
        { "button": { "id": "1", "on": "y" } },
        { "button": { "on": "z" } },
        "button"
    ] } }"#;
    let (setup, all) = found("ids", text);
    let keys = [
        ("problem.entry_twice", Some(3), 1),
        ("problem.entry_without", Some(4), 1),
        ("problem.entry_without", Some(5), 1),
    ];
    assert_eq!(said(&all), keys);
    // All problems are fixed, one after the other.
    let new = all.iter().fold(text.to_owned(), |text, one| put_right(&setup, &text, &one.fixes[0]).0);
    let ids = config::object(&new).unwrap()["bar"]["left"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["button"]["id"].clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["1", "2", "3", "4"]);
}

#[test]
fn one_beside_the_bar() {
    let text = r#"{
    "button": { "id": "a", "on": "x" },
    "bar": { "right": ["clock"] }
}"#;
    let (setup, all) = found("beside", text);
    let commented = "{\n    // mine\n    \"button\": {\n        // its id\n        \"id\": \"a\"\n    },\n    \"bar\": { \"right\": [\"clock\"] }\n}";
    let (its_setup, its) = found("commented", commented);
    let (new, read) = put_right(&its_setup, commented, &its[0].fixes[0]);
    assert!(new.contains("// mine") && new.contains("// its id"), "{new}");
    assert_eq!(read, json!({ "bar": { "right": ["clock", { "button": { "id": "a" } }] } }));
    assert_eq!(said(&all), [("problem.pill_beside_the_bar", Some(2), 2)]);
    let on_it = put_right(&setup, text, &all[0].fixes[0]).1;
    assert_eq!(on_it, json!({ "bar": { "right": ["clock", { "button": { "id": "a", "on": "x" } }] } }));
    assert_eq!(put_right(&setup, text, &all[0].fixes[1]).1, json!({ "bar": { "right": ["clock"] } }));
    assert_eq!(said(&found("other", r#"{ "nope": 1 }"#).1), [("problem.unknown_setting", Some(1), 0)]);
}

#[test]
fn one_that_is_on_the_bar_already() {
    let text = r#"{ "clock": { "sideText": true }, "bar": { "right": ["power", "clock"] } }"#;
    let (setup, all) = found("already", text);
    assert!(matches!(all[0].fixes[..], [Fix::Merge { .. }, Fix::Remove { .. }]), "{all:?}");
    let one = json!({ "bar": { "right": ["power", { "clock": { "sideText": true } }] } });
    assert_eq!(put_right(&setup, text, &all[0].fixes[0]).1, one);
    // Values that aren't settings are left for the user to fix.
    for its in [r#"["cava", "clock"]"#, "false", r#""x""#, "{}"] {
        let text = format!(r#"{{ "clock": {its}, "bar": {{ "right": ["power"] }} }}"#);
        let all = found("shape", &text).1;
        assert_eq!(said(&all), [("problem.pill_beside_the_bar", Some(1), 0)], "{its}");
    }
}

#[test]
fn a_new_one_is_told_apart() {
    let config = json!({ "bar": { "left": [{ "button": { "id": "1" } }, { "mine": ["button"] }] } });
    let own = config.as_object().unwrap();
    assert_eq!(entries::free(own, "button", "id"), "2");
    let rows = json!({ "left": [{ "button": { "id": "1" } }, { "mine": [{ "button": { "id": "2" } }] }] });
    assert_eq!(entries::told_apart(&config["bar"], own, "button", "id"), rows);
}
