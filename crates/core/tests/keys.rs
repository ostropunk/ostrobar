//! Tests the user's shortcuts.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    Object,
    folders::Folders,
    keymap,
    keys::{Act, Elsewhere, Held, Key, Keys, Known, Shortcut, with_vim},
    setup::Setup,
    text,
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn known(preset: &str) -> Known {
    let cards = [("mail".to_owned(), object(&json!({ "mail.reply": ["r"], "mail.star": ["s"] })))];
    let shortcut = |action: &str, pill: &str, keys: &[&str], command: &str| {
        let read = json!({ "keys": keys, "call": command });
        Shortcut { action: action.into(), pill: pill.into(), ..serde_json::from_value(read).unwrap() }
    };
    let desktop = vec![
        shortcut("bar.nav", "", &["Super+b"], "bar nav"),
        shortcut("launcher.toggle", "launcher", &["Super+Space"], "launcher toggle"),
        shortcut("music.toggle", "music", &[], "music toggle"),
    ];
    Known { bar: object(&self::preset(preset)["bar"]), cards: cards.into(), desktop }
}

fn object(json: &Json) -> Object {
    json.as_object().cloned().unwrap()
}

fn preset(name: &str) -> Object {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../keys/{name}.json"));
    text::read(&std::fs::read_to_string(path).unwrap()).unwrap().as_object().cloned().unwrap()
}

fn keys(yours: &str) -> Keys {
    let mut keys = Keys::default();
    keys.read(yours, known("arrows"), Path::new("keys.json"));
    keys
}

const NONE: Held = Held { logo: false, control: false, alt: false, shift: false };

#[test]
fn a_key_is_the_same_written_and_pressed() {
    let shift = Held { shift: true, ..NONE };
    for (written, name, typed, held) in [
        ("Left", "Left", None, NONE),
        ("Shift+Tab", "ISO_Left_Tab", None, shift),
        ("Tab", "Tab", Some('\t'), NONE),
        ("Enter", "KP_Enter", Some('\r'), NONE),
        ("Return", "Return", Some('\r'), NONE),
        ("Space", "space", Some(' '), NONE),
        ("PageDown", "Page_Down", None, NONE),
        ("F11", "F11", None, NONE),
        ("h", "h", Some('h'), NONE),
        ("Shift+r", "R", Some('R'), shift),
        ("Ctrl+f", "f", Some('f'), Held { control: true, ..NONE }),
        ("?", "question", Some('?'), shift),
        ("#", "numbersign", Some('#'), shift),
        ("+", "plus", Some('+'), NONE),
        ("Ctrl++", "plus", Some('+'), Held { control: true, ..NONE }),
        ("5", "5", Some('5'), NONE),
        ("å", "aring", Some('å'), NONE),
    ] {
        assert_eq!(Key::written(written), Some(Key::pressed(name, typed, held)), "{written}");
    }
    assert_ne!(Key::written("Left"), Some(Key::pressed("Left", None, shift)));
    for bad in ["", "Hyper+a", "Lefty", "F25", "ctrl+a"] {
        assert_eq!(Key::written(bad), None, "{bad}");
    }
}

#[test]
fn both_presets_have_every_action() {
    for name in ["arrows", "vim"] {
        let mut keys = Keys::default();
        keys.read("", known(name), Path::new("k"));
        assert!(keys.problems.is_empty(), "{:?}", keys.problems);
        for key in ["Left", "Right", "Up", "Down", "Tab", "Shift+Tab", "Enter", "Escape", "F6", "Shift+F6"] {
            assert!(keys.act(&Key::written(key).unwrap()).is_some(), "{name}: {key}");
        }
        assert_eq!(keys.act(&Key::written("l").unwrap()).is_some(), name == "vim");
    }
}

#[test]
fn yours_go_first_and_whats_wrong_is_said() {
    let yours = r#"{
        "bar": { "bar.left": ["a", "a"], "bar.right": "b",
                 "bar.up": ["b", "Up", "Nokey"],
                 "bar.fly": ["f"] },
        "mail": { "mail.reply": ["x"] }
    }"#;
    let mut keys = keys(yours);
    let act = |keys: &Keys, k| keys.act(&Key::written(k).unwrap());
    assert_eq!(
        ["a", "b", "Up", "Left"].map(|k| act(&keys, k)),
        [Some(Act::Left), Some(Act::Right), Some(Act::Up), None]
    );
    let said: Vec<_> = keys.problems.iter().map(|p| (p.key, p.line.unwrap())).collect();
    assert_eq!(
        said,
        [("problem.keys_twice", 3), ("problem.keys_bad_key", 3), ("problem.keys_unknown_action", 4)],
    );
    let own = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    let of = |keys: &Keys, pill: &str, k| keys.of_pill(pill, Some(&own), &Key::written(k).unwrap());
    assert_eq!((of(&keys, "mail", "x").as_deref(), of(&keys, "mail", "r")), (Some("mail.reply"), None));
    assert_eq!(of(&keys, "other", "s").as_deref(), Some("mail.star"), "as the pill has them");
    let all = |pill: &str| keys.all_of_pill(pill, Some(&own));
    assert_eq!((all("mail")["mail.reply"].as_slice(), all("other").len()), (["x".to_owned()].as_slice(), 2));

    keys.read("{ broken", known("arrows"), Path::new("k"));
    assert_eq!(
        (keys.problems[0].key, act(&keys, "a")),
        ("problem.keys_unreadable", Some(Act::Left)),
        "as it was"
    );
    keys.read("", known("arrows"), Path::new("k"));
    assert_eq!(act(&keys, "Left"), Some(Act::Left), "no file: the preset");
}

#[test]
fn a_key_as_the_file_has_it() {
    let shift = Held { shift: true, ..NONE };
    for (name, typed, held, spelt) in [
        ("R", Some('R'), Held { logo: true, ..shift }, Some("Super+Shift+r")),
        ("Page_Up", None, NONE, Some("PageUp")),
        ("KP_Enter", None, NONE, Some("Enter")),
        ("ISO_Left_Tab", None, shift, Some("Shift+Tab")),
        ("f6", None, NONE, Some("F6")),
        ("XF86AudioPlay", None, NONE, Some("XF86AudioPlay")),
        ("plus", Some('+'), Held { control: true, ..NONE }, Some("Ctrl++")),
        ("question", Some('?'), shift, Some("?")),
        ("dead_acute", None, NONE, None),
    ] {
        assert_eq!(Key::spelling(name, typed, held).as_deref(), spelt, "{name}");
    }
}

#[test]
fn what_isnt_in_the_file_is_as_it_comes() {
    let keys = keys(
        r#"{ "mail": { "mail.reply": ["s"] }, "hyprland": { "music.toggle": ["Super+b"], "launcher.toggle": [] }, "nope": {} }"#,
    );
    let own = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    assert_eq!(keys.of_pill("mail", Some(&own), &Key::written("s").unwrap()).as_deref(), Some("mail.reply"));
    let said: Vec<_> = keys.problems.iter().map(|p| (p.key, p.value("action").unwrap_or_default())).collect();
    assert_eq!(said, [("problem.keys_unknown_part", ""), ("problem.keys_twice", "mail.star")]);
    // The user's own shortcut comes first. A pill's shortcuts only count while the pill is there.
    let of = |pills: &[&str]| {
        let pills: BTreeSet<_> = pills.iter().map(|p| (*p).to_owned()).collect();
        let all = keys.shortcuts(&pills).into_iter();
        all.map(|s| (s.command, s.keys.join(" "))).collect::<Vec<_>>()
    };
    let has = |all: &[(&str, &str)]| {
        all.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>()
    };
    assert_eq!(of(&[]), has(&[("bar nav", "Super+b")]));
    assert_eq!(of(&["music"]), has(&[("bar nav", ""), ("music toggle", "Super+b")]));
}

#[test]
fn keys_that_are_taken_elsewhere() {
    let keys = keys(r#"{ "mail": { "mail.star": ["Left", "Super+q"] } }"#);
    let one = |key: &str, command: Option<&str>, ours| Elsewhere {
        key: Key::written(key).unwrap(),
        shown: key.into(),
        does: "something".into(),
        command: command.map(Into::into),
        ours,
    };
    let there = [
        one("Super+q", None, false),
        one("Super+b", Some("bar nav"), false),
        one("Super+Space", None, false),
        one("F6", None, true),
    ];
    let pills: BTreeSet<_> = ["mail".to_owned(), "launcher".into()].into();
    let clashes = |loaded| keys.clashes(&pills, &there, loaded);
    let said = |all: &[ostrobar_core::problem::Problem]| {
        let one = |p: &ostrobar_core::problem::Problem| format!("{} {}", p.key, p.value("action").unwrap());
        all.iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(said(&keys.problems), ["problem.keys_hidden mail.star"]);
    assert_eq!(
        said(&clashes(false)),
        ["problem.keys_hyprland bar.nextBar", "problem.keys_hyprland mail.star"]
    );
    let all = clashes(true);
    assert_eq!(said(&all)[2..], ["problem.keys_taken launcher.toggle"], "its own command there is no clash");
    let free: Vec<_> = keys.free(&all, &there).iter().map(|p| p.value("key").unwrap().to_owned()).collect();
    assert_eq!(free, ["F1", "s", "Super+a"]);
    let there = there.map(|its| Elsewhere { command: None, ..its });
    let free = keys.free(&keys.clashes(&pills, &there, true), &there);
    let free: BTreeSet<_> = free.iter().map(|p| p.value("key").unwrap()).collect();
    assert_eq!(free, ["F1", "s", "Super+a", "Super+c"].into(), "one each");
}

#[test]
fn changing_them() {
    let keys = keys("");
    let change = |part: &str, action: &str, its: Json| {
        keys.change(&json!({ "part": part, "action": action, "keys": its }))
    };
    assert_eq!(
        change("mail", "mail.reply", json!(["x"])),
        Ok(("mail".into(), object(&json!({ "mail.reply": ["x"] }))))
    );
    assert!(change("hyprland", "bar.nav", json!([])).is_ok());
    for (part, action, its) in [
        ("bar", "bar.left", json!([])),
        ("bar", "bar.fly", json!(["f"])),
        ("nope", "bar.left", json!(["a"])),
        ("mail", "mail.reply", json!(["Nokey"])),
        ("mail", "mail.reply", json!("x")),
    ] {
        assert!(change(part, action, its).is_err(), "{part} {action}");
    }
    let file = "{\n    // mine\n    \"bar\": { \"bar.left\": [\"Left\"], \"bar.up\": [\"k\"] }\n}\n";
    let vim = with_vim(file, true).unwrap();
    assert!(vim.contains("// mine") && vim.contains(r#""bar.left": ["Left", "h"]"#), "{vim}");
    assert_eq!(with_vim(&vim, true), None);
    assert!(with_vim(&vim, false).unwrap().contains(r#""bar.up": ["k"]"#), "the only one stays");
    assert_eq!(with_vim("", true), None, "the preset has them");
}

#[test]
fn every_action_there_is_has_a_name() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nowhere = |name: &str| (name == "HOME").then(|| "/nowhere".to_owned());
    let folders = Folders::new(shipped, PathBuf::new(), nowhere).unwrap();
    let pills: BTreeSet<_> = folders.pills().into_iter().collect();
    let setup = Setup::read(folders);
    assert_eq!(setup.problems, [], "what it comes with has nothing wrong");
    let parts = keymap::parts(&setup, &pills, &[], true);
    let keys = |action: &str| {
        let mut all = parts.iter().filter(|p| p.part == "hyprland").flat_map(|p| &p.actions);
        all.find(|a| a.action == action).map(|a| a.keys.join(" "))
    };
    assert_eq!(keys("bar.nav").as_deref(), Some("Super+b"));
    assert_eq!(keys("launcher.toggle").as_deref(), Some("Super+Space"));
    for action in parts.iter().flat_map(|part| &part.actions) {
        assert!(action.label != action.action && !action.label.starts_with("key_"), "{}", action.action);
    }
}

#[test]
fn a_buttons_keys_are_shown_on_it() {
    let keys = keys(r#"{ "mail": { "mail.reply": ["x"] }, "hyprland": { "launcher.toggle": ["Super+l"] } }"#);
    let own = json!({ "mail.reply": ["r"], "mail.star": ["s"] });
    let tips = keys.tips("mail", Some(&own));
    assert_eq!(tips.get("reply").map(Vec::as_slice), Some(["x".to_owned()].as_slice()), "the user's first");
    assert_eq!(tips.len(), 2);
    let tips = keys.tips("launcher", None);
    assert_eq!(
        tips.get("toggle").map(Vec::as_slice),
        Some(["Super+l".to_owned()].as_slice()),
        "the desktop's, by its call"
    );
    assert!(keys.tips("music", None).is_empty(), "none without a key");
}
