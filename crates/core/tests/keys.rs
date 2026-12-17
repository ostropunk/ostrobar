//! The user's keys.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    Object,
    keys::{Act, Held, Key, Keys},
    text,
};
use serde_json::json;
use std::path::Path;

fn preset(name: &str) -> Object {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../keys/{name}.json"));
    text::read(&std::fs::read_to_string(path).unwrap()).unwrap().as_object().cloned().unwrap()
}

fn keys(yours: &str) -> Keys {
    let mut keys = Keys::default();
    keys.read(yours, &preset("arrows"), Path::new("keys.json"));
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
        keys.read("", &preset(name), Path::new("k"));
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

    keys.read("{ broken", &preset("arrows"), Path::new("k"));
    assert_eq!(
        (keys.problems[0].key, act(&keys, "a")),
        ("problem.keys_unreadable", Some(Act::Left)),
        "as it was"
    );
    keys.read("", &preset("arrows"), Path::new("k"));
    assert_eq!(act(&keys, "Left"), Some(Act::Left), "no file: the preset");
}
