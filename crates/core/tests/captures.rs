//! Tests what captures show, as `"captures"` in config.json says.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    Object,
    captures::{CaptureSettings, CaptureSummary, ListedPart, Visibility},
    entries,
    folders::Folders,
    loaded_settings::LoadedSettings,
    pill_settings::ActiveEntry,
};
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn capture_settings(captures: Json) -> CaptureSettings {
    CaptureSettings::new(&[("captures".to_owned(), captures)].into_iter().collect())
}

#[test]
fn nothing_is_left_out_unless_the_user_says_so() {
    let settings = CaptureSettings::new(&Object::new());
    assert!(settings.is_bar_shown() && settings.are_popups_shown("mail", None));
    assert!(!settings.leaves_something_out());
    assert!(
        !capture_settings(json!({ "pills": { "mail": "shown" }, "apps": { "a": "shown" } }))
            .leaves_something_out()
    );
}

/// The mail pill's notifications are shown by the notification pill, which knows nothing about mail.
#[test]
fn hiding_mail_hides_the_popup_of_a_new_mail() {
    let settings = capture_settings(json!({ "pills": { "mail": "leftOut" } }));
    assert!(!settings.are_popups_shown("notification", None));
    let app_settings = capture_settings(json!({ "apps": { "org.example.Mail": "blackBox" } }));
    assert!(!app_settings.are_popups_shown("notification", None));
    // Unless the user has said so in plain words.
    for own_choice in [json!("shown"), json!("automatic"), json!("leftOut")] {
        let settings = capture_settings(json!({ "popups": own_choice, "pills": { "mail": "leftOut" } }));
        assert_eq!(settings.are_popups_shown("notification", None), own_choice == "shown", "{own_choice}");
    }
}

/// The bar shows the titles and pictures of windows.
#[test]
fn hiding_an_app_hides_the_bar() {
    let apps = json!({ "org.example.App": "leftOut" });
    assert!(!capture_settings(json!({ "apps": apps })).is_bar_shown());
    assert!(capture_settings(json!({ "bar": "shown", "apps": apps })).is_bar_shown());
    let settings = capture_settings(json!({ "bar": "shown", "apps": apps, "pills": { "mail": "leftOut" } }));
    assert!(!settings.is_bar_shown(), "a pill that is hidden is never shown");
}

#[test]
fn one_private_pill_hides_the_whole_bar_and_its_own_popups() {
    let settings = capture_settings(json!({ "pills": { "mail": "leftOut" } }));
    assert!(!settings.is_bar_shown() && settings.leaves_something_out());
    assert!(!settings.are_popups_shown("mail", None));
    assert!(!settings.are_popups_shown("mail", Some(true)), "a group can't show what the user hides");
}

#[test]
fn a_group_of_popups_decides_before_the_setting_for_all() {
    let settings = capture_settings(json!({ "popups": "leftOut" }));
    assert!(settings.is_bar_shown() && settings.leaves_something_out());
    let is_shown = |own_choice| settings.are_popups_shown("clock", own_choice);
    assert_eq!([is_shown(None), is_shown(Some(true)), is_shown(Some(false))], [false, true, false]);
}

/// Somebody who writes a word that doesn't exist has tried to hide something.
#[test]
fn what_cant_be_understood_is_hidden() {
    for word in [json!("hidden"), json!(true), json!(null), json!("blackBox")] {
        assert!(!capture_settings(json!({ "bar": word })).is_bar_shown(), "{word}");
        assert!(!capture_settings(json!({ "pills": { "mail": word } })).is_bar_shown(), "{word}");
    }
    let settings = capture_settings(json!({ "apps": { "a": "blackBox", "b": "blackbox", "c": "shown" } }));
    assert_eq!(settings.window_classes(Visibility::BlackBox), ["a"].into());
    assert_eq!(settings.window_classes(Visibility::LeftOut), ["b"].into());
}

/// The settings are read from a file, because the bar otherwise uses the default for a value of the wrong kind.
#[test]
fn a_mistake_hides_the_bar_and_all_popups_and_is_pointed_out() {
    let mistakes = [
        (r#""leftOut""#, "captures"),
        (r#"["mail"]"#, "captures"),
        (r#"{ "pills": "leftOut" }"#, "captures.pills"),
        (r#"{ "pills": ["mail"], "bar": "shown", "popups": "shown" }"#, "captures.pills"),
        (r#"{ "apps": ["org.example.App"] }"#, "captures.apps"),
        (r#"{ "noBar": true }"#, "captures.noBar"),
        (r#"{ "onlyChosenApps": "yes" }"#, "captures.onlyChosenApps"),
        (r#"{ "chosenApps": "kitty" }"#, "captures.chosenApps"),
        (r#"{ "sharedScreen": true }"#, "captures.sharedScreen"),
        (r#"{ "chosenApps": ["kitty", 1] }"#, "captures.chosenApps"),
        (r#"{ "pilsl": { "mail": "leftOut" } }"#, "captures.pilsl"),
    ];
    for (captures, place) in mistakes {
        let loaded_settings = settings_with_config("mistakes", &format!("{{ \"captures\": {captures} }}"));
        let settings = CaptureSettings::new(loaded_settings.config.all_settings());
        let problems = entries::problems(&loaded_settings);
        remove_home(&loaded_settings);
        assert!(!settings.is_bar_shown() && settings.leaves_something_out(), "{captures}");
        assert!(!settings.are_popups_shown("clock", Some(true)), "{captures}");
        let found: Vec<_> =
            problems.iter().map(|problem| (problem.key, problem.text_value("setting").unwrap())).collect();
        assert_eq!(found, [("problem.wrong_captures", place)], "{captures}");
    }
}

#[test]
fn only_chosen_apps_are_shown() {
    let settings = capture_settings(json!({ "bar": "shown", "popups": "shown", "onlyChosenApps": true,
        "chosenApps": ["kitty", "keepassxc"] }));
    assert!(!settings.is_bar_shown() && !settings.are_all_popups_shown() && settings.leaves_something_out());
    assert!(!settings.are_popups_shown("clock", Some(true)), "the list has no popups");
    let classes = ["kitty", "keepassxc", "org.keepassxc.KeePassXC"];
    assert_eq!(settings.chosen_window_classes(), Some(classes.into()));
}

#[test]
fn a_shared_screen_hides_nothing() {
    let settings = capture_settings(json!({ "sharedScreen": "DP-1" }));
    assert_eq!(settings.shared_screen(), Some("DP-1"));
    assert!(!settings.leaves_something_out());
    assert_eq!(capture_settings(json!({ "sharedScreen": "" })).shared_screen(), None);
}

#[test]
fn the_list_is_only_used_when_it_is_on() {
    let settings = capture_settings(json!({ "onlyChosenApps": false, "chosenApps": ["kitty"] }));
    assert!(settings.chosen_window_classes().is_none() && !settings.leaves_something_out());
    // Somebody who writes something else than false has tried to hide something.
    for value in [json!(true), json!("yes"), json!(null), json!(0)] {
        let settings = capture_settings(json!({ "onlyChosenApps": value }));
        assert_eq!(settings.chosen_window_classes(), Some([].into()), "{value}");
    }
}

#[test]
fn a_chosen_app_is_listed_once_and_marked() {
    let loaded_settings = settings_with_config("chosen", "{}");
    let settings = capture_settings(
        json!({ "onlyChosenApps": true, "chosenApps": ["keepassxc", "org.example.Closed"] }),
    );
    let open_apps = ["org.keepassxc.KeePassXC".to_owned(), "org.example.Open".to_owned()];
    let summary =
        CaptureSummary::new(&settings, false, &loaded_settings.folders, "en", &[], open_apps, |_| None);
    remove_home(&loaded_settings);
    assert!(summary.has_only_chosen_apps);
    let apps: Vec<_> = summary.apps.iter().map(|app| (app.name.as_str(), app.is_chosen)).collect();
    let expected = [
        ("passwordPrompts", false),
        ("keepassxc", true),
        ("org.example.Closed", true),
        ("org.example.Open", false),
    ];
    assert_eq!(apps, expected);
}

#[test]
fn password_prompts_are_many_windows() {
    let settings =
        capture_settings(json!({ "apps": { "passwordPrompts": "leftOut", "org.example.App": "leftOut" } }));
    let classes = settings.window_classes(Visibility::LeftOut);
    assert!(classes.contains("gcr-prompter") && classes.contains("org.example.App"), "{classes:?}");
    assert!(!classes.contains("passwordPrompts"));
}

fn settings_with_config(name: &str, config: &str) -> LoadedSettings {
    let home = std::env::temp_dir().join(format!("ostrobar-captures-{name}-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".config/ostrobar")).unwrap();
    std::fs::write(home.join(".config/ostrobar/config.json"), config).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home_path = home.display().to_string();
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| home_path.clone())).unwrap();
    LoadedSettings::read(folders)
}

fn remove_home(loaded_settings: &LoadedSettings) {
    let config_folder = loaded_settings.config.user_path().parent().unwrap();
    std::fs::remove_dir_all(config_folder.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn a_choice_that_doesnt_exist_is_pointed_out() {
    let config = "{ \"captures\": {\n\"bar\": \"hidden\",\n\"pills\": { \"mail\": \"leftOut\",\n\"clock\": \"blackBox\" },\n\"apps\": { \"a\": \"blackBox\" } } }";
    let loaded_settings = settings_with_config("choices", config);
    let problems = entries::problems(&loaded_settings);
    remove_home(&loaded_settings);
    let found: Vec<_> = problems
        .iter()
        .map(|problem| {
            (
                problem.key,
                problem.text_value("setting").unwrap(),
                problem.text_value("choices").unwrap(),
                problem.line,
            )
        })
        .collect();
    let key = "problem.unknown_capture_choice";
    let expected = [
        (key, "captures.bar", "automatic, shown, leftOut", Some(2)),
        (key, "captures.pills.clock", "shown, leftOut", Some(4)),
    ];
    assert_eq!(found, expected);
}

#[test]
fn the_summary_lists_what_can_be_left_out() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| "/nowhere".into())).unwrap();
    let active_pill = |pill: &str| ActiveEntry {
        pill: pill.into(),
        instance: pill.into(),
        entry_settings: Object::new(),
        can_open: true,
        is_on_side_bar: false,
        gets_location: false,
        is_only_service: false,
    };
    let settings = capture_settings(
        json!({ "pills": { "gone": "leftOut" }, "apps": { "org.example.Old": "blackBox" } }),
    );
    let app_title = |app: &str| match app {
        "org.keepassxc.KeePassXC" => Some("KeePassXC".to_owned()),
        "org.example.Open" => Some("Open app".to_owned()),
        _ => None,
    };
    let open_apps = ["org.example.Open".to_owned(), String::new(), "org.example.Open".to_owned()];
    let active_pills = [active_pill("mail"), active_pill("clock"), active_pill("clock")];
    let summary =
        json!(CaptureSummary::new(&settings, false, &folders, "en", &active_pills, open_apps, app_title));
    let names_of = |key: &str| -> Vec<(String, String, bool)> {
        let text = |part: &Json, key: &str| part[key].as_str().unwrap().to_owned();
        let parts = summary[key].as_array().unwrap().iter();
        parts
            .map(|part| (text(part, "name"), text(part, "visibility"), part["isSuggested"] == true))
            .collect()
    };
    let part =
        |name: &str, visibility: &str, is_suggested| (name.to_owned(), visibility.to_owned(), is_suggested);
    assert_eq!(
        names_of("pills"),
        [part("clock", "shown", false), part("gone", "leftOut", false), part("mail", "shown", true)]
    );
    assert_eq!(
        names_of("apps"),
        [
            part("passwordPrompts", "shown", true),
            part("org.keepassxc.KeePassXC", "shown", true),
            part("org.example.Open", "shown", false),
            part("org.example.Old", "blackBox", false),
        ]
    );
    assert_eq!([&summary["bar"], &summary["popups"]], [&json!("leftOut"), &json!("leftOut")]);
    assert_eq!(summary["leavesSomethingOut"], json!(true));
}

/// Returns the apps in the summary as (name, title, is hidden, is suggested, is open).
fn listed_apps(captures: &Json, open_apps: &[&str]) -> Vec<(String, String, bool, bool, bool)> {
    let loaded_settings = settings_with_config("listed", "{}");
    let summary = CaptureSummary::new(
        &capture_settings(captures.clone()),
        false,
        &loaded_settings.folders,
        "en",
        &[],
        open_apps.iter().map(|&name| name.to_owned()),
        |app| (app.to_lowercase() == "keepassxc").then(|| "KeePassXC".to_owned()),
    );
    remove_home(&loaded_settings);
    let describe = |app: ListedPart| {
        (app.name, app.title, app.visibility != Visibility::Shown, app.is_suggested, app.is_open)
    };
    summary.apps.into_iter().map(describe).collect()
}

/// The same program has another name in X11, in an older version or from Flathub.
#[test]
fn a_password_manager_is_hidden_under_all_its_names() {
    for name in ["org.keepassxc.KeePassXC", "keepassxc", "KeePassXC"] {
        let settings = capture_settings(json!({ "apps": { name: "leftOut" } }));
        let classes = settings.window_classes(Visibility::LeftOut);
        assert_eq!(classes, ["org.keepassxc.KeePassXC", "keepassxc"].into(), "{name}");
    }
}

#[test]
fn a_hidden_app_that_nobody_knows_is_marked() {
    let settings = capture_settings(
        json!({ "apps": { "org.example.Open": "leftOut", "org.example.Installed": "blackBox",
        "org.exmple.Typo": "leftOut", "org.example.Shown": "shown", "passwordPrompts": "leftOut", "keepassxc": "leftOut" } }),
    );
    let loaded_settings = settings_with_config("not-found", "{}");
    let title_of = |app: &str| (app == "org.example.Installed").then(|| "Installed".to_owned());
    let open_apps = ["org.example.Open".to_owned()];
    let summary =
        CaptureSummary::new(&settings, false, &loaded_settings.folders, "en", &[], open_apps, title_of);
    remove_home(&loaded_settings);
    let not_found = summary.apps.into_iter().filter(|app| app.is_not_found).map(|app| app.name);
    assert_eq!(not_found.collect::<Vec<_>>(), ["org.exmple.Typo"]);
}

#[test]
fn an_app_with_several_names_is_listed_once_and_recognised() {
    let app = |name: &str, title: &str, is_hidden, is_suggested, is_open| {
        (name.to_owned(), title.to_owned(), is_hidden, is_suggested, is_open)
    };
    let prompts = |is_open| app("passwordPrompts", "", false, true, is_open);
    assert_eq!(
        listed_apps(&json!({}), &["KeePassXC", "GCR-prompter"]),
        [prompts(true), app("org.keepassxc.KeePassXC", "KeePassXC", false, true, true)]
    );
    // The name that the user has written stays, or the choice couldn't be changed on the page.
    assert_eq!(
        listed_apps(&json!({ "apps": { "keepassxc": "leftOut" } }), &["org.keepassxc.KeePassXC"]),
        [prompts(false), app("keepassxc", "KeePassXC", true, true, true)]
    );
    assert_eq!(
        listed_apps(&json!({}), &["org.example.App"])[2],
        app("org.example.App", "org.example.App", false, false, true)
    );
}

/// With the plugin, captures show a copy of the bar without the hidden pills. That must never happen when something else hides the bar, or
/// when nobody knows which pill the user tried to hide.
#[test]
fn a_copy_of_the_bar_is_only_shown_when_pills_alone_are_hidden() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| "/nowhere".into())).unwrap();
    // The list of notifications has those about new mail too.
    const BOTH: Option<&[&str]> = Some(&["mail", "notification"]);
    let hidden_mail = json!({ "mail": "leftOut" });
    let hidden_app = json!({ "org.example.App": "leftOut" });
    for (captures, expected) in [
        (json!({ "pills": hidden_mail }), BOTH),
        (json!({ "pills": { "mail": "leftOut", "clock": "shown" } }), BOTH),
        (json!({ "pills": hidden_mail, "popups": "shown" }), Some(&["mail"][..])),
        (json!({ "pills": { "mail": "leftOut", "notification": "shown" } }), Some(&["mail"])),
        (json!({ "pills": hidden_mail, "apps": hidden_app, "bar": "shown" }), BOTH),
        (json!({}), None),
        (json!({ "apps": hidden_app, "bar": "shown" }), None),
        (json!({ "pills": hidden_mail, "apps": hidden_app }), None),
        (json!({ "pills": hidden_mail, "bar": "leftOut" }), None),
        (json!({ "pills": hidden_mail, "bar": "misspelled" }), None),
        (json!({ "pills": hidden_mail, "misspelled": true }), None),
        (json!({ "pills": hidden_mail, "onlyChosenApps": true }), None),
        (json!({ "pills": { "mail": "leftOut", "misspelled": "leftOut" } }), None),
    ] {
        let settings = capture_settings(captures.clone());
        let left_out_pills = settings.pills_left_out_of_copy(&folders);
        let expected_pills = expected.map(|names| names.iter().map(ToString::to_string).collect());
        assert_eq!(left_out_pills, expected_pills, "{captures}");
        let is_hidden_by_pill = !settings.is_bar_shown() && expected.is_some();
        for has_plugin in [false, true] {
            let summary = CaptureSummary::new(&settings, has_plugin, &folders, "en", &[], [], |_| None);
            let is_shown = settings.is_bar_shown() || has_plugin && is_hidden_by_pill;
            assert_eq!(summary.bar == Visibility::Shown, is_shown, "{captures}, {has_plugin}");
            assert_eq!(summary.leaves_something_out, captures != json!({}), "{captures}, {has_plugin}");
        }
    }
}

/// With the plugin, a hidden pill doesn't hide the bar, but a misspelled name does.
#[test]
fn only_a_misspelled_name_hides_the_bar_with_the_plugin() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folders =
        Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| "/nowhere".into())).unwrap();
    let settings = capture_settings(json!({ "pills": { "clock": "leftOut", "clcok": "leftOut" } }));
    let summary = |has_plugin| CaptureSummary::new(&settings, has_plugin, &folders, "en", &[], [], |_| None);
    assert_eq!(summary(true).titles_that_hide_bar(), ["clcok"]);
    assert_eq!(summary(false).titles_that_hide_bar(), ["clcok", "clock"]);
}
