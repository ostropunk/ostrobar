//! What a pill that manages the bar gets, and what it may change.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    folders::Folders,
    manage::{Change, change, get},
    setup::Setup,
};
use serde_json::json;
use std::path::{Path, PathBuf};

fn setup() -> Setup {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nowhere = |name: &str| (name == "HOME").then(|| "/nowhere".to_owned());
    Setup::read(Folders::new(shipped, PathBuf::new(), nowhere).unwrap())
}

#[test]
fn what_is_asked_for_is_given() {
    let names = ["settings", "own", "theme", "themes", "language", "languages", "sizes"].map(Into::into);
    let got = get(&setup(), &names).unwrap();
    assert_eq!(
        (got["theme"]["name"].as_str(), got["language"].as_str()),
        (Some("everforest/dark"), Some("en"))
    );
    assert_eq!((&got["own"], &got["settings"]["hoverPeek"]), (&json!({}), &json!(true)));
    let themes = got["themes"].as_array().unwrap();
    let latte = themes.iter().find(|t| t["name"] == "catppuccin/latte").unwrap();
    assert_eq!(
        (&latte["title"], &latte["variant"], &latte["light"]),
        (&json!("Catppuccin"), &json!("Latte"), &json!(true))
    );
    assert!(themes.iter().all(|t| t["colors"].as_object().is_some_and(|c| c.len() == 10)));
    assert!(got["languages"].as_array().unwrap().contains(&json!({ "code": "sv", "name": "Svenska" })));
    let radius = got["sizes"].as_array().unwrap().iter().find(|s| s["key"] == "radius").unwrap();
    assert_eq!(*radius, json!({ "key": "radius", "least": 0.0, "most": 12.0, "value": 5.0, "own": false }));
    assert!(get(&setup(), &["passwords".into()]).is_err());
}

#[test]
fn only_what_the_bar_has_and_of_its_kind() {
    let setup = setup();
    let try_it = |key: &str, member: Option<&str>, value| {
        let mut data = json!({ "key": key, "value": value });
        if let Some(member) = member {
            data["member"] = json!(member);
        }
        change(&setup, &data)
    };
    let right = Change { key: "look".into(), member: Some("radius".into()), value: Some(json!(8)) };
    assert_eq!(try_it("look", Some("radius"), json!(8)), Ok(right));
    assert_eq!(try_it("look", Some("radius"), json!(null)).unwrap().value, None, "back to the theme's");
    assert!(
        try_it("theme", None, json!("nord/dark")).is_ok() && try_it("fonts", Some("bar"), json!("X")).is_ok()
    );
    for (key, member, value) in [
        ("nope", None, json!(1)),
        ("theme", None, json!(1)),
        ("theme", Some("x"), json!(1)),
        ("hoverPeek", None, json!("true")),
        ("look", Some("radius"), json!(13)),
        ("look", Some("radius"), json!("8")),
        ("look", Some("nope"), json!(8)),
        ("fonts", Some("nope"), json!("x")),
    ] {
        assert!(try_it(key, member, value.clone()).is_err(), "{key} {member:?} {value}");
    }
    assert!(change(&setup, &json!("theme")).is_err());
}
