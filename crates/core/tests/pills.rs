//! Tests which pills run, how many instances they have, and where their programs are.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    config::{Config, ConfigTexts},
    folders::Folders,
    pills::{
        InstalledPill, MissingPart, ProtocolForm, ResourceLimits, add_service_pills, instance_name,
        instances_on_bars, package_name,
    },
};
use serde_json::json;
use std::{fs, path::Path};

#[test]
fn the_same_entry_on_two_screens_is_one_instance() {
    let user_config = json!({
        "bar": { "left": [{ "lockKey": { "key": "num" } }, { "lockKey": { "key": "caps" } }, "clock"] },
        "monitors": { "B": { "left": [{ "lockKey": { "key": "caps", "hiddenByCards": true } }, { "clock": { "x": 1 } }] }, "C": false }
    });
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(ConfigTexts { defaults: "{}", user: &user_config.to_string(), last_good: "" });
    let bars: Vec<_> = ["A", "B", "C"].iter().flat_map(|screen| config.bars(screen)).collect();
    let pills = instances_on_bars(&bars);
    assert_eq!(
        json!(pills),
        json!({ "clock": { "clock": {}, "clock 2": { "x": 1 } }, "lockKey": { "lockKey": { "key": "num" }, "lockKey 2": { "key": "caps" } } })
    );
    let caps_pill = &bars[1].start[0].pills[0];
    assert_eq!(instance_name(&pills["lockKey"], &caps_pill.settings), Some("lockKey 2"));
}

#[test]
fn services_run_without_being_on_a_bar() {
    let user_config = json!({ "bar": { "left": ["clock"] }, "services": [{ "clock": { "x": 1 } }, { "mail": { "y": 2 } }, "mail", 7] });
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(ConfigTexts { defaults: "{}", user: &user_config.to_string(), last_good: "" });
    let mut pills = instances_on_bars(&config.bars("A"));
    let added = add_service_pills(&mut pills, &config.services());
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
    let environment = |name: &str| (name == "HOME").then(|| base.join("home").display().to_string());
    let folders = Folders::new(base.join("shipped"), base.join("bin"), environment).unwrap();
    write(
        "shipped/pills/lockKey/LockKeyConfig.json",
        r#"{ "sideText": true, "settings": { "key": "num", "a": 1 } } // ok"#,
    );
    assert_eq!(InstalledPill::new(&folders, "lockKey"), Err(MissingPart::Program));
    assert_eq!(InstalledPill::new(&folders, "nothere"), Err(MissingPart::Folder));
    write("bin/ostrobar-lockKey", "");
    let shipped_pill = InstalledPill::new(&folders, "lockKey").unwrap();
    assert_eq!(shipped_pill.program, base.join("bin/ostrobar-lockKey"));
    let own_settings = json!({ "key": "caps" }).as_object().cloned().unwrap();
    assert_eq!(
        json!(shipped_pill.with_default_settings(&[("x".to_owned(), own_settings.clone())].into())),
        json!({ "x": { "key": "caps", "a": 1 } })
    );
    assert!(
        shipped_pill.shows_text_on_side(&own_settings)
            && !shipped_pill.shows_text_on_side(json!({ "sideText": false }).as_object().unwrap())
    );

    assert_eq!(
        (shipped_pill.protocol_form(), shipped_pill.limits()),
        (ProtocolForm::Simple, ResourceLimits::default())
    );

    // The user's own pill comes before the bar's, and the program `pill` comes before the script `pill.py`.
    write("home/.config/ostrobar/pills/lockKey/pill.py", "");
    write(
        "home/.config/ostrobar/pills/lockKey/LockKeyConfig.json",
        r#"{ "api": 1, "limits": { "memory": 1024, "cpu": 0 } }"#,
    );
    let user_pill = InstalledPill::new(&folders, "lockKey").unwrap();
    assert!(user_pill.is_python() && user_pill.protocol_form() == ProtocolForm::Full);
    assert_eq!(user_pill.limits(), ResourceLimits { memory_mb: 1024, ..ResourceLimits::default() });
    write("home/.config/ostrobar/pills/lockKey/pill", "");
    let user_pill = InstalledPill::new(&folders, "lockKey").unwrap();
    assert_eq!(user_pill.program, base.join("home/.config/ostrobar/pills/lockKey/pill"));
    assert!(InstalledPill::possible_files(&folders, "lockKey").contains(&user_pill.program));
    for invalid_name in ["", "..", "../x", "a/b", "nope"] {
        assert_eq!(InstalledPill::new(&folders, invalid_name), Err(MissingPart::Folder), "{invalid_name}");
    }
    let problem_key =
        |pill: &str| MissingPart::Folder.to_problem(pill, package_name(&folders, pill), "c".into()).key;
    assert_eq!(problem_key("mail"), "problem.no_pill", "there's no list of them");
    write("shipped/pills.json", r#"{ "mail": { "package": "ostrobar-mail" } }"#);
    assert_eq!((problem_key("mail"), problem_key("nope")), ("problem.pill_not_installed", "problem.no_pill"));
    fs::remove_dir_all(&base).unwrap();
}
