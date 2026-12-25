//! Tests what a pill that manages the bar is told, and what it may change.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    folders::Folders,
    loaded_settings::LoadedSettings,
    manage::{SettingChange, check_change, requested_values},
    pill_settings::{ActiveEntry, pill_page, setting_changes as pill_change},
};
use serde_json::json;
use std::path::{Path, PathBuf};

fn shipped_settings() -> LoadedSettings {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home_variable = |name: &str| (name == "HOME").then(|| "/nowhere".to_owned());
    LoadedSettings::read(Folders::new(shipped, PathBuf::new(), home_variable).unwrap())
}

#[test]
fn what_is_asked_for_is_given() {
    let requested_names =
        ["settings", "userSettings", "theme", "themes", "language", "languages", "sizes"].map(Into::into);
    let values = requested_values(&shipped_settings(), &[], &requested_names).unwrap();
    assert_eq!(
        (values["theme"]["name"].as_str(), values["language"].as_str()),
        (Some("everforest/dark"), Some("en"))
    );
    assert_eq!((&values["userSettings"], &values["settings"]["hoverPeek"]), (&json!({}), &json!(true)));
    let themes = values["themes"].as_array().unwrap();
    let latte = themes.iter().find(|theme| theme["name"] == "catppuccin/latte").unwrap();
    assert_eq!(
        (&latte["title"], &latte["variant"], &latte["light"]),
        (&json!("Catppuccin"), &json!("Latte"), &json!(true))
    );
    assert!(themes.iter().all(|theme| theme["colors"].as_object().is_some_and(|colors| colors.len() == 10)));
    assert!(values["languages"].as_array().unwrap().contains(&json!({ "code": "sv", "name": "Svenska" })));
    let radius = values["sizes"].as_array().unwrap().iter().find(|size| size["key"] == "radius").unwrap();
    assert_eq!(
        *radius,
        json!({ "key": "radius", "min": 0.0, "max": 12.0, "value": 5.0, "isSetByUser": false })
    );
    assert!(requested_values(&shipped_settings(), &[], &["passwords".into()]).is_err());
}

#[test]
fn only_what_the_bar_has_and_of_its_kind() {
    let setup = shipped_settings();
    let check_value = |key: &str, member: Option<&str>, value| {
        let mut data = json!({ "key": key, "value": value });
        if let Some(member) = member {
            data["member"] = json!(member);
        }
        check_change(&setup, &[], &data)
    };
    let expected_change =
        SettingChange { key: "look".into(), member: Some("radius".into()), value: Some(json!(8)) };
    assert_eq!(check_value("look", Some("radius"), json!(8)), Ok(expected_change));
    assert_eq!(check_value("look", Some("radius"), json!(null)).unwrap().value, None, "back to the theme's");
    assert!(
        check_value("theme", None, json!("nord/dark")).is_ok()
            && check_value("fonts", Some("bar"), json!("X")).is_ok()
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
        assert!(check_value(key, member, value.clone()).is_err(), "{key} {member:?} {value}");
    }
    assert!(check_change(&setup, &[], &json!("theme")).is_err());
}

#[test]
fn settings_the_defaults_only_tell_of() {
    let check_setting =
        |key: &str, value| check_change(&shipped_settings(), &[], &json!({ "key": key, "value": value }));
    assert!(
        check_setting("automations", json!([{ "doNotDisturb": true }])).is_ok()
            && check_setting("automationsOn", json!(null)).is_ok()
    );
    assert!(check_setting("automations", json!({})).is_err() && check_setting("home", json!({})).is_err());
}

#[test]
fn whose_wallpaper_it_is() {
    let home = std::env::temp_dir().join(format!("ostrobar-core-wallpaper-{}", std::process::id()));
    let (config, theme) = (home.join(".config/ostrobar"), home.join(".local/state/ostrobar/theme"));
    let wallpaper_folder = home.join("ostrobar/wallpapers");
    [&config, &theme, &wallpaper_folder].iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
    let picture = wallpaper_folder.join("nord-dark.jpg");
    std::fs::write(&picture, "x").unwrap();
    std::os::unix::fs::symlink(&picture, theme.join("wallpaper")).unwrap();
    let wallpaper_with = |pictures| {
        let text = json!({ "theme": "nord/dark", "wallpaper": { "pictures": pictures } });
        std::fs::write(config.join("config.json"), text.to_string()).unwrap();
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let environment = |name: &str| (name == "HOME").then(|| home.to_str().unwrap().to_owned());
        let loaded_settings =
            LoadedSettings::read(Folders::new(shipped, PathBuf::new(), environment).unwrap());
        requested_values(&loaded_settings, &[], &["wallpaper".into()]).unwrap()["wallpaper"].clone()
    };
    let (theme_wallpaper, own_wallpaper) =
        (wallpaper_with(json!({})), wallpaper_with(json!({ "default": "a", "nord": "b", "nord/dark": " " })));
    std::fs::remove_dir_all(&home).unwrap();
    assert!(theme_wallpaper["picturePath"].as_str().unwrap().ends_with("nord-dark.jpg"));
    assert_eq!((&theme_wallpaper["isFromTheme"], &theme_wallpaper["pictureKey"]), (&json!(true), &json!("")));
    assert!(theme_wallpaper["credit"].as_str().unwrap().contains("National Gallery of Art"));
    assert_eq!(own_wallpaper["pictureKey"], "nord", "the most exact one that says something");
}

/// Returns a home folder with a pill of the user's own in it, and the folders for it.
fn home_with_pill() -> (PathBuf, Folders) {
    let home = std::env::temp_dir().join(format!("ostrobar-core-about-{}", std::process::id()));
    let folder = home.join(".config/ostrobar/pills/sky");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(folder.join("languages")).unwrap();
    std::fs::write(folder.join("pill.py"), "").unwrap();
    let config = r#"// A pill.
{
    "extras": { "sky.now": "The weather, for others." },
    "storedData": "the_clouds",
    "settings": {
        // where it comes from; one of
        // "smhi"     SMHI (Sweden)
        // "metno"    MET Norway
        "provider": "smhi",
        // who to ask
        // when it fails
        "contact": "",
        "warnAt": 0.85,     // this full (0-1)
        "mounts": ["/"], "on": true,
        "stop": { "id": 1 }
    },
    "shownWhen": { "contact": { "provider": ["metno"] } }
}"#;
    std::fs::write(folder.join("SkyConfig.json"), config).unwrap();
    let texts = r#"{ "text": { "pill_name": "Himlen", "setting.warnAt": "Varna vid", "setting.provider": "Källa", "the_clouds": "molnen",
        "setting.provider.option.metno": "Norge" } }"#;
    std::fs::write(folder.join("languages/sv.json"), texts).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home_path = home.display().to_string();
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| home_path.clone())).unwrap();
    (home, folders)
}

fn pill_on_bar(own: serde_json::Value) -> ActiveEntry {
    ActiveEntry {
        pill: "sky".into(),
        instance: "sky".into(),
        entry_settings: own.as_object().cloned().unwrap(),
        can_open: true,
        is_on_side_bar: true,
        gets_location: true,
        is_only_service: false,
    }
}

#[test]
fn what_captures_show_is_one_of_the_choices() {
    let check = |member: &str, value: serde_json::Value| {
        check_change(
            &shipped_settings(),
            &[],
            &json!({ "key": "captures", "member": member, "value": value }),
        )
    };
    for (member, value) in [
        ("bar", json!("leftOut")),
        ("pills", json!({ "mail": "leftOut" })),
        ("apps", json!({ "a": "blackBox" })),
    ] {
        assert!(check(member, value).is_ok(), "{member}");
    }
    for (member, value) in [
        ("bar", json!("blackBox")),
        ("bar", json!(true)),
        ("pills", json!({ "mail": "hidden" })),
        ("sound", json!("shown")),
    ] {
        assert!(check(member, value).is_err(), "{member}");
    }
    assert!(
        check_change(&shipped_settings(), &[], &json!({ "key": "captures", "value": { "bar": "x" } }))
            .is_err()
    );
}

#[test]
fn where_the_user_is_isnt_given_or_changed() {
    let home = std::env::temp_dir().join(format!("ostrobar-places-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".config/ostrobar")).unwrap();
    let config = r#"{ "location": { "name": "Here", "lat": 12.25, "lon": 34.5 }, "home": "keyring" }"#;
    std::fs::write(home.join(".config/ostrobar/config.json"), config).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home_path = home.display().to_string();
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| home_path.clone())).unwrap();
    let user_setup = LoadedSettings::read(folders);
    let values =
        requested_values(&user_setup, &[], &["settings", "userSettings", "locationStorage"].map(Into::into))
            .unwrap();
    std::fs::remove_dir_all(home).unwrap();
    assert_eq!(values["locationStorage"], json!({ "bar": "config", "home": "keyring", "atHome": false }));
    let values_text = values.to_string();
    assert!(!values_text.contains("Here") && !values_text.contains("12.25"), "{values_text}");
    // The place in the default config isn't the user's.
    let default_values = requested_values(&shipped_settings(), &[], &["locationStorage".into()]).unwrap();
    assert_eq!(default_values["locationStorage"], json!({ "bar": "", "home": "", "atHome": false }));
    for key in ["location", "home"] {
        assert!(
            check_change(&shipped_settings(), &[], &json!({ "key": key, "value": null })).is_err(),
            "{key}"
        );
    }
}

#[test]
fn a_pills_settings_with_their_help() {
    let (home, folders) = home_with_pill();
    let extras = json!({ "extras": { "sky.now": true } }).as_object().cloned().unwrap();
    let pill =
        pill_page(&folders, "sv", &extras, &pill_on_bar(json!({ "warnAt": 0.5, "hiddenByCards": true })))
            .unwrap();
    assert_eq!(
        (pill.title.as_str(), pill.extras[0].on, pill.extras[0].description.as_str()),
        ("Himlen", true, "The weather, for others.")
    );
    assert_eq!((pill.knows_location, pill.stored_data.as_str()), (true, "molnen"));
    let keys: Vec<_> = pill.settings.iter().map(|setting| (setting.key.as_str(), setting.kind)).collect();
    let expected_kinds = [
        ("provider", "text"),
        ("warnAt", "number"),
        ("mounts", "list"),
        ("on", "boolean"),
        ("stop", "object"),
    ];
    assert_eq!(keys, expected_kinds, "in their order, and not the one that doesn't apply");
    let provider = &pill.settings[0];
    assert_eq!(
        (provider.name.as_str(), provider.note.as_str(), provider.is_set_by_user),
        ("Källa", "where it comes from; one of", false)
    );
    let options: Vec<_> =
        provider.options.iter().map(|option| [option.value.as_str(), &option.name, &option.note]).collect();
    assert_eq!(options, [["smhi", "smhi", "SMHI (Sweden)"], ["metno", "Norge", "MET Norway"]]);
    let warn_setting = &pill.settings[1];
    assert_eq!(
        (
            warn_setting.name.as_str(),
            warn_setting.note.as_str(),
            &warn_setting.value,
            warn_setting.is_set_by_user
        ),
        ("Varna vid", "this full (0-1)", &json!(0.5), true)
    );
    let pill_with_metno =
        pill_page(&folders, "sv", &extras, &pill_on_bar(json!({ "provider": "metno" }))).unwrap();
    assert_eq!(
        (pill_with_metno.settings[1].key.as_str(), pill_with_metno.settings[1].note.as_str()),
        ("contact", "who to ask when it fails")
    );

    // Changing a setting.
    let changed_settings = |own_settings, key: &str, value: Option<serde_json::Value>| {
        let changes = pill_change(&folders, &pill_on_bar(own_settings), key, value.as_ref());
        changes.map(serde_json::Value::Object)
    };
    assert_eq!(changed_settings(json!({}), "warnAt", Some(json!(0.9))), Ok(json!({ "warnAt": 0.9 })));
    let own_settings = json!({ "provider": "metno", "contact": "me", "hiddenByCards": true });
    assert_eq!(
        changed_settings(own_settings.clone(), "provider", Some(json!("smhi"))),
        Ok(json!({ "provider": null, "contact": null }))
    );
    assert_eq!(
        changed_settings(own_settings, "provider", None),
        Ok(json!({ "provider": null, "contact": null })),
        "the default is smhi too"
    );
    assert_eq!(
        changed_settings(json!({}), "opensAs", Some(json!("panel"))),
        Ok(json!({ "opensAs": "panel" }))
    );
    for (key, value) in
        [("nope", json!(1)), ("warnAt", json!("0.9")), ("opensAs", json!("window")), ("sideText", json!(1))]
    {
        assert!(changed_settings(json!({}), key, Some(value)).is_err(), "{key}");
    }
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn only_folders_are_pills() {
    let pills = shipped_settings().folders.pill_names();
    assert!(pills.contains(&"clock".into()));
    assert!(!pills.iter().any(|name| name.contains('.')), "{pills:?}");
}
