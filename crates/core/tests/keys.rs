//! Tests the user's shortcuts.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    Object,
    folders::Folders,
    json_text, keymap,
    keys::{BarAction, CompositorKey, DefaultKeys, Key, Keys, Modifiers, Shortcut, with_vim_keys},
    loaded_settings::LoadedSettings,
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn default_keys(preset: &str) -> DefaultKeys {
    let cards = [("mail".to_owned(), object(&json!({ "mail.reply": ["r"], "mail.star": ["s"] })))];
    let shortcut = |action: &str, pill: &str, keys: &[&str], command: &str| {
        let fields = json!({ "keys": keys, "call": command });
        Shortcut { action: action.into(), pill: pill.into(), ..serde_json::from_value(fields).unwrap() }
    };
    let desktop = vec![
        shortcut("bar.toggleKeyboard", "", &["Super+b"], "bar toggleKeyboard"),
        shortcut("launcher.toggle", "launcher", &["Super+Space"], "launcher toggle"),
        shortcut("music.toggle", "music", &[], "music toggle"),
    ];
    DefaultKeys { bar: object(&self::preset(preset)["bar"]), cards: cards.into(), desktop }
}

fn object(json: &Json) -> Object {
    json.as_object().cloned().unwrap()
}

fn preset(name: &str) -> Object {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../keys/{name}.json"));
    json_text::read_json(&std::fs::read_to_string(path).unwrap()).unwrap().as_object().cloned().unwrap()
}

fn read_keys(user_text: &str) -> Keys {
    let mut keys = Keys::default();
    keys.read(user_text, default_keys("arrows"), Path::new("keys.json"));
    keys
}

const NO_MODIFIERS: Modifiers = Modifiers { logo: false, control: false, alt: false, shift: false };

#[test]
fn a_key_is_the_same_written_and_pressed() {
    let shift = Modifiers { shift: true, ..NO_MODIFIERS };
    for (key_text, name, typed_character, modifiers) in [
        ("Left", "Left", None, NO_MODIFIERS),
        ("Shift+Tab", "ISO_Left_Tab", None, shift),
        ("Tab", "Tab", Some('\t'), NO_MODIFIERS),
        ("Enter", "KP_Enter", Some('\r'), NO_MODIFIERS),
        ("Return", "Return", Some('\r'), NO_MODIFIERS),
        ("Space", "space", Some(' '), NO_MODIFIERS),
        ("PageDown", "Page_Down", None, NO_MODIFIERS),
        ("F11", "F11", None, NO_MODIFIERS),
        ("h", "h", Some('h'), NO_MODIFIERS),
        ("Shift+r", "R", Some('R'), shift),
        ("Ctrl+f", "f", Some('f'), Modifiers { control: true, ..NO_MODIFIERS }),
        ("?", "question", Some('?'), shift),
        ("#", "numbersign", Some('#'), shift),
        ("+", "plus", Some('+'), NO_MODIFIERS),
        ("Ctrl++", "plus", Some('+'), Modifiers { control: true, ..NO_MODIFIERS }),
        ("5", "5", Some('5'), NO_MODIFIERS),
        ("å", "aring", Some('å'), NO_MODIFIERS),
    ] {
        assert_eq!(
            Key::from_text(key_text),
            Some(Key::from_press(name, typed_character, modifiers)),
            "{key_text}"
        );
    }
    assert_ne!(Key::from_text("Left"), Some(Key::from_press("Left", None, shift)));
    for unknown_key in ["", "Hyper+a", "Lefty", "F25", "ctrl+a"] {
        assert_eq!(Key::from_text(unknown_key), None, "{unknown_key}");
    }
}

#[test]
fn both_presets_have_every_action() {
    for name in ["arrows", "vim"] {
        let mut keys = Keys::default();
        keys.read("", default_keys(name), Path::new("k"));
        assert!(keys.problems.is_empty(), "{:?}", keys.problems);
        for key in ["Left", "Right", "Up", "Down", "Tab", "Shift+Tab", "Enter", "Escape", "F6", "Shift+F6"] {
            assert!(keys.bar_action(&Key::from_text(key).unwrap()).is_some(), "{name}: {key}");
        }
        assert_eq!(keys.bar_action(&Key::from_text("l").unwrap()).is_some(), name == "vim");
    }
}

#[test]
fn user_keys_go_first_and_problems_are_reported() {
    let user_text = r#"{
        "bar": { "bar.left": ["a", "a"], "bar.right": "b",
                 "bar.up": ["b", "Up", "Nokey"],
                 "bar.fly": ["f"] },
        "mail": { "mail.reply": ["x"] }
    }"#;
    let mut keys = read_keys(user_text);
    let bar_action = |keys: &Keys, k| keys.bar_action(&Key::from_text(k).unwrap());
    assert_eq!(
        ["a", "b", "Up", "Left"].map(|k| bar_action(&keys, k)),
        [Some(BarAction::Left), Some(BarAction::Right), Some(BarAction::Up), None]
    );
    let bar_actions = keys.part_actions("bar");
    let (_, left_keys) = bar_actions.iter().find(|(action, _)| action == "bar.left").unwrap();
    assert_eq!(left_keys, &["a"], "a key that is written twice is only there once");
    let problem_lines: Vec<_> = keys.problems.iter().map(|p| (p.key, p.line.unwrap())).collect();
    assert_eq!(
        problem_lines,
        [("problem.keys_twice", 3), ("problem.keys_bad_key", 3), ("problem.keys_unknown_action", 4)],
    );
    let pill_keys = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    let pill_action =
        |keys: &Keys, pill: &str, k| keys.pill_action(pill, Some(&pill_keys), &Key::from_text(k).unwrap());
    assert_eq!(
        (pill_action(&keys, "mail", "x").as_deref(), pill_action(&keys, "mail", "r")),
        (Some("mail.reply"), None)
    );
    assert_eq!(pill_action(&keys, "other", "s").as_deref(), Some("mail.star"), "as the pill has them");
    let all_pill_keys = |pill: &str| keys.pill_keys(pill, Some(&pill_keys));
    assert_eq!(
        (all_pill_keys("mail")["mail.reply"].as_slice(), all_pill_keys("other").len()),
        (["x".to_owned()].as_slice(), 2)
    );

    keys.read("{ broken", default_keys("arrows"), Path::new("k"));
    assert_eq!(
        (keys.problems[0].key, bar_action(&keys, "a")),
        ("problem.keys_unreadable", Some(BarAction::Left)),
        "as it was"
    );
    keys.read("", default_keys("arrows"), Path::new("k"));
    assert_eq!(bar_action(&keys, "Left"), Some(BarAction::Left), "no file: the preset");
}

#[test]
fn a_key_as_the_file_has_it() {
    let shift = Modifiers { shift: true, ..NO_MODIFIERS };
    for (name, typed_character, modifiers, expected) in [
        ("R", Some('R'), Modifiers { logo: true, ..shift }, Some("Super+Shift+r")),
        ("Page_Up", None, NO_MODIFIERS, Some("PageUp")),
        ("KP_Enter", None, NO_MODIFIERS, Some("Enter")),
        ("ISO_Left_Tab", None, shift, Some("Shift+Tab")),
        ("f6", None, NO_MODIFIERS, Some("F6")),
        ("XF86AudioPlay", None, NO_MODIFIERS, Some("XF86AudioPlay")),
        ("plus", Some('+'), Modifiers { control: true, ..NO_MODIFIERS }, Some("Ctrl++")),
        ("question", Some('?'), shift, Some("?")),
        ("dead_acute", None, NO_MODIFIERS, None),
    ] {
        assert_eq!(Key::text_of_press(name, typed_character, modifiers).as_deref(), expected, "{name}");
    }
}

#[test]
fn actions_not_in_the_file_keep_their_default_keys() {
    let keys = read_keys(
        r#"{ "mail": { "mail.reply": ["s"] }, "hyprland": { "music.toggle": ["Super+b"], "launcher.toggle": [] }, "nope": {} }"#,
    );
    let pill_keys = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    assert_eq!(
        keys.pill_action("mail", Some(&pill_keys), &Key::from_text("s").unwrap()).as_deref(),
        Some("mail.reply")
    );
    let problem_actions: Vec<_> =
        keys.problems.iter().map(|p| (p.key, p.text_value("action").unwrap_or_default())).collect();
    assert_eq!(problem_actions, [("problem.keys_unknown_part", ""), ("problem.keys_twice", "mail.star")]);
    // The user's own shortcut comes first. A pill's shortcuts only count while the pill is there.
    let commands_and_keys = |pills: &[&str]| {
        let pills: BTreeSet<_> = pills.iter().map(|p| (*p).to_owned()).collect();
        let shortcuts = keys.shortcuts(&pills).into_iter();
        shortcuts.map(|s| (s.command, s.keys.join(" "))).collect::<Vec<_>>()
    };
    let expected = |pairs: &[(&str, &str)]| {
        pairs.iter().map(|(command, keys)| ((*command).to_owned(), (*keys).to_owned())).collect::<Vec<_>>()
    };
    assert_eq!(commands_and_keys(&[]), expected(&[("bar toggleKeyboard", "Super+b")]));
    assert_eq!(
        commands_and_keys(&["music"]),
        expected(&[("bar toggleKeyboard", ""), ("music toggle", "Super+b")])
    );
}

#[test]
fn keys_that_clash_with_the_compositors() {
    let keys = read_keys(r#"{ "mail": { "mail.star": ["Left", "Super+q"] } }"#);
    let compositor_key = |key: &str, command: Option<&str>, is_from_bar| CompositorKey {
        key: Key::from_text(key).unwrap(),
        shown_key: key.into(),
        description: "something".into(),
        command: command.map(Into::into),
        is_from_bar,
    };
    let compositor_keys = [
        compositor_key("Super+q", None, false),
        compositor_key("Super+b", Some("bar toggleKeyboard"), false),
        compositor_key("Super+Space", None, false),
        compositor_key("F6", None, true),
    ];
    let pills: BTreeSet<_> = ["mail".to_owned(), "launcher".into()].into();
    let find_clashes = |has_bar_shortcuts| keys.find_clashes(&pills, &compositor_keys, has_bar_shortcuts);
    let problem_texts = |problems: &[ostrobar_core::problem::Problem]| {
        let problem_text =
            |p: &ostrobar_core::problem::Problem| format!("{} {}", p.key, p.text_value("action").unwrap());
        problems.iter().map(problem_text).collect::<Vec<_>>()
    };
    assert_eq!(problem_texts(&keys.problems), ["problem.keys_hidden mail.star"]);
    assert_eq!(
        problem_texts(&find_clashes(false)),
        ["problem.keys_hyprland bar.nextBar", "problem.keys_hyprland mail.star"]
    );
    let all_clashes = find_clashes(true);
    assert_eq!(
        problem_texts(&all_clashes)[2..],
        ["problem.keys_taken launcher.toggle"],
        "its own command there is no clash"
    );
    let free_keys: Vec<_> = keys
        .suggest_free_keys(&all_clashes, &compositor_keys)
        .iter()
        .map(|p| p.text_value("key").unwrap().to_owned())
        .collect();
    assert_eq!(free_keys, ["F1", "s", "Super+a"]);
    let keys_without_commands =
        compositor_keys.map(|compositor_key| CompositorKey { command: None, ..compositor_key });
    let suggestions = keys
        .suggest_free_keys(&keys.find_clashes(&pills, &keys_without_commands, true), &keys_without_commands);
    let free_keys: BTreeSet<_> = suggestions.iter().map(|p| p.text_value("key").unwrap()).collect();
    assert_eq!(free_keys, ["F1", "s", "Super+a", "Super+c"].into(), "one each");
}

#[test]
fn a_change_of_keys_is_checked() {
    let keys = read_keys("");
    let read_change = |part: &str, action: &str, new_keys: Json| {
        keys.read_change(&json!({ "part": part, "action": action, "keys": new_keys }))
    };
    assert_eq!(
        read_change("mail", "mail.reply", json!(["x"])),
        Ok(("mail".into(), object(&json!({ "mail.reply": ["x"] }))))
    );
    assert!(read_change("hyprland", "bar.toggleKeyboard", json!([])).is_ok());
    for (part, action, bad_keys) in [
        ("bar", "bar.left", json!([])),
        ("bar", "bar.fly", json!(["f"])),
        ("nope", "bar.left", json!(["a"])),
        ("mail", "mail.reply", json!(["Nokey"])),
        ("mail", "mail.reply", json!("x")),
    ] {
        assert!(read_change(part, action, bad_keys).is_err(), "{part} {action}");
    }
    let file = "{\n    // mine\n    \"bar\": { \"bar.left\": [\"Left\"], \"bar.up\": [\"k\"] }\n}\n";
    let vim_text = with_vim_keys(file, true).unwrap();
    assert!(vim_text.contains("// mine") && vim_text.contains(r#""bar.left": ["Left", "h"]"#), "{vim_text}");
    assert_eq!(with_vim_keys(&vim_text, true), None);
    assert!(with_vim_keys(&vim_text, false).unwrap().contains(r#""bar.up": ["k"]"#), "the only one stays");
    assert_eq!(with_vim_keys("", true), None, "the preset has them");
}

#[test]
fn every_action_there_is_has_a_name() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let environment = |name: &str| (name == "HOME").then(|| "/nowhere".to_owned());
    let folders = Folders::new(shipped, PathBuf::new(), environment).unwrap();
    let pills: BTreeSet<_> = folders.pill_names().into_iter().collect();
    let loaded_settings = LoadedSettings::read(folders);
    assert_eq!(loaded_settings.problems, [], "what it comes with has nothing wrong");
    let parts = keymap::describe_parts(&loaded_settings, &pills, &[], true);
    let keys_of = |action: &str| {
        let mut actions = parts.iter().filter(|p| p.part == "hyprland").flat_map(|p| &p.actions);
        actions.find(|a| a.action == action).map(|a| a.keys.join(" "))
    };
    assert_eq!(keys_of("bar.toggleKeyboard").as_deref(), Some("Super+b"));
    assert_eq!(keys_of("launcher.toggle").as_deref(), Some("Super+Space"));
    for action in parts.iter().flat_map(|part| &part.actions) {
        assert!(action.label != action.action && !action.label.starts_with("key_"), "{}", action.action);
    }
}

#[test]
fn a_buttons_keys_are_shown_on_it() {
    let keys =
        read_keys(r#"{ "mail": { "mail.reply": ["x"] }, "hyprland": { "launcher.toggle": ["Super+l"] } }"#);
    let pill_keys = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    let mail_keys = keys.button_keys("mail", Some(&pill_keys));
    assert_eq!(
        mail_keys.get("reply").map(Vec::as_slice),
        Some(["x".to_owned()].as_slice()),
        "the user's first"
    );
    assert_eq!(mail_keys.len(), 2);
    let launcher_keys = keys.button_keys("launcher", None);
    assert_eq!(
        launcher_keys.get("toggle").map(Vec::as_slice),
        Some(["Super+l".to_owned()].as_slice()),
        "the desktop's, by its call"
    );
    assert!(keys.button_keys("music", None).is_empty(), "none without a key");
}
