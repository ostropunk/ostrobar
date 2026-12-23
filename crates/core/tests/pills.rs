//! Tests which pills run, how many instances they have, and where their programs are.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    config::{Config, Texts},
    folders::Folders,
    pills::{Form, Found, Limits, Missing, add_services, instance, package, wanted},
};
use serde_json::json;
use std::{fs, path::Path};

#[test]
fn the_same_entry_on_two_screens_is_one_instance() {
    let yours = json!({
        "bar": { "left": [{ "lockKey": { "key": "num" } }, { "lockKey": { "key": "caps" } }, "clock"] },
        "monitors": { "B": { "left": [{ "lockKey": { "key": "caps", "yields": true } }, { "clock": { "x": 1 } }] }, "C": false }
    });
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(Texts { defaults: "{}", yours: &yours.to_string(), last_good: "" });
    let bars: Vec<_> = ["A", "B", "C"].iter().flat_map(|s| config.bars(s)).collect();
    let pills = wanted(&bars);
    assert_eq!(
        json!(pills),
        json!({ "clock": { "clock": {}, "clock 2": { "x": 1 } }, "lockKey": { "lockKey": { "key": "num" }, "lockKey 2": { "key": "caps" } } })
    );
    let caps = &bars[1].start[0].pills[0];
    assert_eq!(instance(&pills["lockKey"], &caps.settings), Some("lockKey 2"));
}

#[test]
fn services_run_without_being_on_a_bar() {
    let yours = json!({ "bar": { "left": ["clock"] }, "services": [{ "clock": { "x": 1 } }, { "mail": { "y": 2 } }, "mail", 7] });
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(Texts { defaults: "{}", yours: &yours.to_string(), last_good: "" });
    let mut pills = wanted(&config.bars("A"));
    let added = add_services(&mut pills, &config.services());
    assert_eq!(added.into_iter().collect::<Vec<_>>(), ["mail"]);
    assert_eq!(json!(pills), json!({ "clock": { "clock": {} }, "mail": { "mail": { "y": 2 } } }));
}

#[test]
fn a_pill_is_found_in_the_users_folder_first() {
    let base = std::env::temp_dir().join(format!("ostrobar-core-pills-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let write = |path: &str, text: &str| {
        let path = base.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    let env = |name: &str| (name == "HOME").then(|| base.join("home").display().to_string());
    let folders = Folders::new(base.join("shipped"), base.join("bin"), env).unwrap();
    write(
        "shipped/pills/lockKey/LockKeyConfig.json",
        r#"{ "sideText": true, "settings": { "key": "num", "a": 1 } } // ok"#,
    );
    assert_eq!(Found::new(&folders, "lockKey"), Err(Missing::Program));
    assert_eq!(Found::new(&folders, "nothere"), Err(Missing::Folder));
    write("bin/ostrobar-lockKey", "");
    let found = Found::new(&folders, "lockKey").unwrap();
    assert_eq!(found.program, base.join("bin/ostrobar-lockKey"));
    let own = json!({ "key": "caps" }).as_object().cloned().unwrap();
    assert_eq!(
        json!(found.filled(&[("x".to_owned(), own.clone())].into())),
        json!({ "x": { "key": "caps", "a": 1 } })
    );
    assert!(found.side_text(&own) && !found.side_text(json!({ "sideText": false }).as_object().unwrap()));

    assert_eq!((found.form(), found.limits()), (Form::Simple, Limits::default()));

    // The user's own pill comes before the bar's, and the program `pill` comes before the script `pill.py`.
    write("home/.config/ostrobar/pills/lockKey/pill.py", "");
    write(
        "home/.config/ostrobar/pills/lockKey/LockKeyConfig.json",
        r#"{ "api": 1, "limits": { "memory": 1024, "cpu": 0 } }"#,
    );
    let own = Found::new(&folders, "lockKey").unwrap();
    assert!(own.is_python() && own.form() == Form::Full);
    assert_eq!(own.limits(), Limits { memory: 1024, ..Limits::default() });
    write("home/.config/ostrobar/pills/lockKey/pill", "");
    let own = Found::new(&folders, "lockKey").unwrap();
    assert_eq!(own.program, base.join("home/.config/ostrobar/pills/lockKey/pill"));
    assert!(Found::files(&folders, "lockKey").contains(&own.program));
    for bad in ["", "..", "../x", "a/b", "nope"] {
        assert_eq!(Found::new(&folders, bad), Err(Missing::Folder), "{bad}");
    }
    let key = |pill: &str| Missing::Folder.problem(pill, package(&folders, pill), "c".into()).key;
    assert_eq!(key("mail"), "problem.no_pill", "there's no list of them");
    write("shipped/pills.json", r#"{ "mail": { "package": "ostrobar-mail" } }"#);
    assert_eq!((key("mail"), key("nope")), ("problem.pill_not_installed", "problem.no_pill"));
    fs::remove_dir_all(&base).unwrap();
}
