//! Tests the mistakes that are found in the pills' entries, and the fixes for them.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    config,
    entries::{self, Fix},
    folders::Folders,
    loaded_settings::LoadedSettings,
    problem::Problem,
};
use serde_json::{Value as Json, json};
use std::{env, fs, path::Path, path::PathBuf};

/// Returns the setup with this config, and its home folder.
fn settings_from_text(name: &str, text: &str) -> (LoadedSettings, PathBuf) {
    let home = env::temp_dir().join(format!("ostrobar-entries-{name}-{}", std::process::id()));
    fs::create_dir_all(home.join(".config/ostrobar")).unwrap();
    fs::write(home.join(".config/ostrobar/config.json"), text).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home_clone = home.clone();
    let folders = Folders::new(shipped, PathBuf::new(), move |name| {
        (name == "HOME").then(|| home_clone.display().to_string())
    });
    (LoadedSettings::read(folders.unwrap()), home)
}

fn settings_and_problems(name: &str, text: &str) -> (LoadedSettings, Vec<Problem>) {
    let (loaded_settings, home) = settings_from_text(name, text);
    let problems = entries::problems(&loaded_settings);
    fs::remove_dir_all(home).unwrap();
    (loaded_settings, problems)
}

/// Returns the key and the line of each problem, and how many fixes it has.
fn problem_summaries(problems: &[Problem]) -> Vec<(&str, Option<usize>, usize)> {
    problems.iter().map(|problem| (problem.key, problem.line, problem.fixes.len())).collect()
}

fn apply_fix(loaded_settings: &LoadedSettings, text: &str, fix: &Fix) -> (String, Json) {
    let fixed_text = fix.apply(text, "{}", loaded_settings.config.all_settings()).unwrap();
    let fixed_config = Json::Object(config::read_object(&fixed_text).unwrap());
    (fixed_text, fixed_config)
}

#[test]
fn good_entries_have_no_problems() {
    let text = r#"{ "bar": {
        "left": ["workspaces", { "button": { "id": "a", "on": "x", "hiddenByCards": true } }, { "button": { "id": "b" } }],
        "right": [{ "box": [{ "clock": { "sideText": true, "dateTime": { "clock": "12h" }, "units": {}, "hideFirst": true } }], "cardsOpenTowards": true }]
    } }"#;
    assert!(problem_summaries(&settings_and_problems("well", text).1).is_empty());
    assert!(problem_summaries(&settings_and_problems("nothing", "{}").1).is_empty());
}

/// Returns the names that the unknown settings are shown with, and their lines.
fn unknown_settings(problems: &[Problem]) -> Vec<(&str, Option<usize>)> {
    let unknown = problems.iter().filter(|problem| problem.key == "problem.unknown_setting");
    unknown.map(|problem| (problem.text_value("setting").unwrap(), problem.line)).collect()
}

#[test]
fn unknown_names_inside_the_bars_settings_are_reported() {
    let text = r#"{
        "lens": { "zoom": 2,
            "edge": 4 },
        "captures": { "bar": "leftOut", "noSound": true },
        "extras": { "mail.compose": true, "mail.other": true, "somebodysPill.now": true, "battery.other": true },
        "modes": { "work": { "when": {}, "over": true,
            "notifications": { "popups": [], "bells": [] } } },
        "automations": [{ "from": "22:00", "to": "07:00", "quiet": true }],
        "bar": { "side": { "left": { "left": ["clock"] } },
            "right": [{ "tools": ["clock"], "anchor": true, "wide": true }] }
    }"#;
    let expected = [
        ("lens.edge", Some(3)),
        ("extras.mail.other", Some(5)),
        ("modes.work.over", Some(6)),
        ("modes.work.notifications.bells", Some(7)),
        ("automations.quiet", Some(8)),
        ("bar/right/tools.wide", Some(10)),
    ];
    assert_eq!(unknown_settings(&settings_and_problems("inside", text).1), expected);
}

#[test]
fn mistakes_in_the_prompters_settings_are_reported() {
    let text = r#"{ "prompter": { "wordsPerMinute": "fast", "textSiz": 50, "width": 40, "hiddenInCaptures": "yes",
        "keys": { "toggle": "Space",
            "forwrad": ["Down"], "back": ["Up"] } } }"#;
    let (_, problems) = settings_and_problems("prompter", text);
    let found: Vec<_> = problems.iter().map(|p| (p.key, p.text_value("setting").unwrap(), p.line)).collect();
    let expected = [
        ("problem.unknown_setting", "prompter.textSiz", Some(1)),
        ("problem.unknown_setting", "prompter.keys.forwrad", Some(3)),
        ("problem.wrong_kind", "prompter.wordsPerMinute", Some(1)),
        ("problem.wrong_kind", "prompter.hiddenInCaptures", Some(1)),
        ("problem.wrong_kind", "prompter.keys.toggle", Some(2)),
    ];
    assert_eq!(found, expected);
}

#[test]
fn unknown_names_inside_a_pills_settings_are_reported() {
    let text = r#"{ "bar": { "left": [
        { "departures": { "colors": { "metro": "red", "subway": "blue" }, "stop": { "id": "1", "nam": "Main Street" } } },
        { "notification": { "popupGroups": [
            { "name": "chat", "app": ["a"], "where": { "x": 4, "z": 5 } }, { "name": "rest", "app": [] }] } }
    ] } }"#;
    let (_, problems) = settings_and_problems("inside-pills", text);
    let found: Vec<_> = problems.iter().map(|p| (p.key, p.text_value("setting").unwrap(), p.line)).collect();
    let expected = [
        ("stop.nam", Some(2)),
        ("colors.subway", Some(2)),
        ("popupGroups.app", Some(3)),
        ("popupGroups.where.z", Some(3)),
    ];
    assert_eq!(found, expected.map(|(setting, line)| ("problem.entry_unknown", setting, line)));
}

/// A pill's own defaults only have names that it reads.
#[test]
fn the_pills_defaults_have_no_unknown_names() {
    let pills_folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pills");
    for (pill, config_name) in
        [("departures", "DeparturesConfig.json"), ("notification", "NotificationConfig.json")]
    {
        let pill_config = fs::read_to_string(pills_folder.join(pill).join(config_name)).unwrap();
        let settings = config::read_object(&pill_config).unwrap()["settings"].clone();
        let text = json!({ "bar": { "left": [{ pill: settings }] } }).to_string();
        assert!(problem_summaries(&settings_and_problems(pill, &text).1).is_empty(), "{pill}");
    }
}

/// The default config is what the user copies from, so every name in it must be known.
#[test]
fn the_default_config_has_no_unknown_names() {
    let default_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config.default.json");
    let default_config = fs::read_to_string(default_path).unwrap();
    assert_eq!(unknown_settings(&settings_and_problems("defaults", &default_config).1), []);
}

#[test]
fn a_misspelled_setting_is_renamed() {
    let text = r#"{ "bar": { "left": [
        // the lamp
        { "button": { "id": "a", "chek": "true", "on": "x" } },
        { "button": { "id": "b", "somethingElse": 1 } }
    ] } }"#;
    let (loaded_settings, problems) = settings_and_problems("misspelled", text);
    assert_eq!(
        problem_summaries(&problems),
        [("problem.entry_unknown", Some(3), 1), ("problem.entry_unknown", Some(4), 0)]
    );
    let (fixed_text, fixed_config) = apply_fix(&loaded_settings, text, &problems[0].fixes[0]);
    assert_eq!(fixed_text, text.replace("chek", "check"), "nothing else is touched");
    assert_eq!(
        fixed_config["bar"]["left"][0],
        json!({ "button": { "id": "a", "check": "true", "on": "x" } })
    );
}

#[test]
fn missing_and_repeated_ids_are_fixed() {
    let text = r#"{ "bar": { "left": [
        { "button": { "id": "1", "on": "x" } },
        { "button": { "id": "1", "on": "y" } },
        { "button": { "on": "z" } },
        "button"
    ] } }"#;
    let (loaded_settings, problems) = settings_and_problems("ids", text);
    let expected = [
        ("problem.entry_twice", Some(3), 1),
        ("problem.entry_without", Some(4), 1),
        ("problem.entry_without", Some(5), 1),
    ];
    assert_eq!(problem_summaries(&problems), expected);
    // All problems are fixed, one after the other.
    let fixed_text = problems
        .iter()
        .fold(text.to_owned(), |text, problem| apply_fix(&loaded_settings, &text, &problem.fixes[0]).0);
    let ids = config::read_object(&fixed_text).unwrap()["bar"]["left"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["button"]["id"].clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["1", "2", "3", "4"]);
}

#[test]
fn a_pill_beside_the_bar_is_moved_or_removed() {
    let text = r#"{
    "button": { "id": "a", "on": "x" },
    "bar": { "right": ["clock"] }
}"#;
    let (loaded_settings, problems) = settings_and_problems("beside", text);
    let commented = "{\n    // mine\n    \"button\": {\n        // its id\n        \"id\": \"a\"\n    },\n    \"bar\": { \"right\": [\"clock\"] }\n}";
    let (commented_setup, commented_problems) = settings_and_problems("commented", commented);
    let (fixed_text, fixed_config) = apply_fix(&commented_setup, commented, &commented_problems[0].fixes[0]);
    assert!(fixed_text.contains("// mine") && fixed_text.contains("// its id"), "{fixed_text}");
    assert_eq!(fixed_config, json!({ "bar": { "right": ["clock", { "button": { "id": "a" } }] } }));
    assert_eq!(problem_summaries(&problems), [("problem.pill_beside_the_bar", Some(2), 2)]);
    let moved_config = apply_fix(&loaded_settings, text, &problems[0].fixes[0]).1;
    assert_eq!(
        moved_config,
        json!({ "bar": { "right": ["clock", { "button": { "id": "a", "on": "x" } }] } })
    );
    assert_eq!(
        apply_fix(&loaded_settings, text, &problems[0].fixes[1]).1,
        json!({ "bar": { "right": ["clock"] } })
    );
    assert_eq!(
        problem_summaries(&settings_and_problems("other", r#"{ "nope": 1 }"#).1),
        [("problem.unknown_setting", Some(1), 0)]
    );
}

#[test]
fn a_pill_already_on_the_bar_is_merged() {
    let text = r#"{ "clock": { "sideText": true }, "bar": { "right": ["power", "clock"] } }"#;
    let (loaded_settings, problems) = settings_and_problems("already", text);
    assert!(
        matches!(problems[0].fixes[..], [Fix::MergeIntoEntry { .. }, Fix::RemovePill { .. }]),
        "{problems:?}"
    );
    let merged_config = json!({ "bar": { "right": ["power", { "clock": { "sideText": true } }] } });
    assert_eq!(apply_fix(&loaded_settings, text, &problems[0].fixes[0]).1, merged_config);
    // Values that aren't settings are left for the user to fix.
    for value in [r#"["cava", "clock"]"#, "false", r#""x""#, "{}"] {
        let text = format!(r#"{{ "clock": {value}, "bar": {{ "right": ["power"] }} }}"#);
        let problems = settings_and_problems("shape", &text).1;
        assert_eq!(problem_summaries(&problems), [("problem.pill_beside_the_bar", Some(1), 0)], "{value}");
    }
}

#[test]
fn a_new_entry_gets_an_unused_id() {
    let config = json!({ "bar": { "left": [{ "button": { "id": "1" } }, { "mine": ["button"] }] } });
    let config_object = config.as_object().unwrap();
    assert_eq!(entries::unused_id(config_object, "button", "id"), "2");
    let rows = json!({ "left": [{ "button": { "id": "1" } }, { "mine": [{ "button": { "id": "2" } }] }] });
    assert_eq!(entries::with_ids(&config["bar"], config_object, "button", "id"), rows);
}
