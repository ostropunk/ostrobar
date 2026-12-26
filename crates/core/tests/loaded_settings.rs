//! Tests the setup with real files: those that come with the bar, and those in a user's home folder.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{config::Source, folders::Folders, json_text, loaded_settings::LoadedSettings};
use ostrobar_fuzz::explore;
use ostrobar_protocol::look::{COLORS, Color};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A temporary home folder, which is removed after the test.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = Self(std::env::temp_dir().join(format!("ostrobar-core-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&home.0);
        fs::create_dir_all(&home.0).unwrap();
        home
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn config(&self, text: &str) {
        self.write(".config/ostrobar/config.json", text);
    }

    fn folders(&self) -> Folders {
        Folders::new(repository(), PathBuf::new(), |name| {
            (name == "HOME").then(|| self.0.display().to_string())
        })
        .unwrap()
    }

    fn read(&self) -> LoadedSettings {
        LoadedSettings::read(self.folders())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn problem_keys(loaded_settings: &LoadedSettings) -> Vec<&str> {
    loaded_settings.problems.iter().map(|problem| problem.key).collect()
}

fn json_files(folder: &str) -> Vec<PathBuf> {
    let paths_in = |folder: PathBuf| {
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect::<Vec<_>>()
    };
    let top_paths = paths_in(repository().join(folder));
    let inner_paths = top_paths.iter().filter(|path| path.is_dir()).flat_map(|p| paths_in(p.clone()));
    top_paths
        .iter()
        .cloned()
        .chain(inner_paths)
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .collect()
}

#[test]
fn a_new_user_gets_the_defaults() {
    let home = Home::new("new");
    let loaded_settings = home.read();
    assert_eq!(
        (loaded_settings.config.source(), loaded_settings.theme.name.as_str()),
        (Source::Defaults, "everforest/dark")
    );
    assert_eq!((loaded_settings.language.code.as_str(), problem_keys(&loaded_settings)), ("en", vec![]));
    assert_eq!((loaded_settings.config.bars("DP-1").len(), loaded_settings.config_to_save()), (1, None));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0, "nothing is written");
}

/// A colour that the themes don't have is drawn as magenta. The names are found in the code, as `color_named("text")`, and as
/// `hex("text")` in the files that write CSS.
#[test]
fn the_code_only_asks_for_colours_that_the_themes_have() {
    let mut folders = vec![repository().join("crates"), repository().join("pills")];
    let mut found_count = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap()) {
            let path = entry.path();
            let is_in = |name: &str| path.file_name().is_some_and(|file_name| file_name == name);
            if entry.file_type().unwrap().is_dir() {
                // The tests ask for names that don't exist.
                if !is_in("tests") && !is_in("target") {
                    folders.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let code = fs::read_to_string(&path).unwrap();
            let calls: &[&str] =
                if is_in("style.rs") { &["color_named(\"", " hex(\""] } else { &["color_named(\""] };
            for name in calls.iter().flat_map(|call| code.split(call).skip(1)) {
                let name = name.split('"').next().unwrap();
                assert!(COLORS.contains(&name), "{}: no theme has the colour {name}", path.display());
                found_count += 1;
            }
        }
    }
    assert!(found_count > 40, "the calls are written in another way now, so the test has to be changed");
}

#[test]
fn every_theme_has_every_colour_and_can_be_made_readable() {
    let home = Home::new("themes");
    let themes = json_files("themes");
    assert!(themes.len() > 15);
    for path in themes.iter().filter(|path| !path.ends_with("base.json")) {
        let name = format!(
            "{}/{}",
            path.parent().unwrap().file_name().unwrap().display(),
            path.file_stem().unwrap().display()
        );
        home.config(&format!(r#"{{ "theme": "{name}", "contrast": "readable" }}"#));
        let theme = home.read().theme;
        assert_eq!(theme.name, name);
        for color in COLORS.iter().filter(|color| **color != "clear") {
            assert_ne!(theme.color_named(color).to_hex(), "#ff00ff", "{name}: {color}");
        }
        for surface in ["bg", "bgRaised", "bgHigh"] {
            assert!(
                theme.color_named("textFaint").contrast(theme.color_named(surface)) >= 4.5,
                "{name} on {surface}"
            );
        }
        let (background, text_color) = theme.tab_colors(&Color::theme("yellow"));
        assert!(text_color.contrast(background) >= 4.5, "{name}: a tab in a colour of its own");
        assert!(theme.icon("bell").is_some(), "{name}: the icons it inherits");
    }
}

#[test]
fn every_language_reads_and_english_has_what_the_bar_says() {
    for path in json_files("languages") {
        let file = json_text::read_json(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(
            file["locale"].is_string() && file["decimal"].is_string() && file["text"]["close"].is_string(),
            "{path:?}"
        );
    }
    let english =
        json_text::read_json(&fs::read_to_string(repository().join("languages/en.json")).unwrap()).unwrap();
    for key in [
        "line",
        "a_comma_missing_at_the_end",
        "kind.list",
        "kind.null",
        "kind.object",
        "kind.boolean",
        "kind.number",
        "kind.text",
    ] {
        assert!(english["text"][key].is_string(), "{key}");
    }
}

#[test]
fn a_theme_of_the_users_goes_first_and_may_inherit_any() {
    let home = Home::new("own");
    home.write(
        ".config/ostrobar/themes/nord/dark.json",
        r##"{ "inherits": "gruvbox/dark", "palette": { "x": "#010203" }, "colors": { "bg": "x" } }"##,
    );
    home.config(r#"{ "theme": "nord/dark" }"#);
    let theme = home.read().theme;
    assert_eq!(theme.color_named("bg").to_hex(), "#010203");
    assert!(
        theme.color_named("text").to_hex() != "#ff00ff" && theme.icon("bell").is_some(),
        "through gruvbox to the base"
    );
}

#[test]
fn what_is_not_there_is_said_and_the_bar_goes_on() {
    let home = Home::new("missing");
    home.config("{\n \"theme\": \"nope/dark\",\n \"language\": \"xx\" }");
    let mut loaded_settings = home.read();
    assert_eq!(problem_keys(&loaded_settings), ["problem.no_language", "problem.no_theme"]);
    assert_eq!(
        (
            loaded_settings.problems[1].line,
            loaded_settings.theme.name.as_str(),
            loaded_settings.language.code.as_str()
        ),
        (Some(2), "everforest/dark", "en")
    );
    assert!(loaded_settings.language.describe_problem(&loaded_settings.problems[1]).contains("nope/dark"));

    home.config(r#"{ "theme": "nord/dark", "language": "sv" }"#);
    loaded_settings.reload();
    assert_eq!(
        (
            loaded_settings.theme.name.as_str(),
            loaded_settings.language.code.as_str(),
            problem_keys(&loaded_settings)
        ),
        ("nord/dark", "sv", vec![])
    );
    // When the config has invalid names again, the current theme and language stay.
    home.config(r#"{ "theme": "../../etc/x", "language": "../en" }"#);
    loaded_settings.reload();
    assert_eq!(
        (loaded_settings.theme.name.as_str(), loaded_settings.language.code.as_str()),
        ("nord/dark", "sv")
    );
    assert_eq!(loaded_settings.language.t("close", &[]), "Stäng");
}

#[test]
fn a_broken_theme_keeps_its_look_and_a_circle_ends() {
    let home = Home::new("broken");
    let path = ".config/ostrobar/themes/mine/dark.json";
    home.write(path, r##"{ "inherits": "base", "colors": { "bg": "#010203" } }"##);
    home.config(r#"{ "theme": "mine/dark" }"#);
    let mut loaded_settings = home.read();
    home.write(path, r##"{ "inherits": "base", "colors": { "bg": "##);
    loaded_settings.reload();
    assert_eq!(
        (loaded_settings.theme.name.as_str(), loaded_settings.theme.color_named("bg").to_hex().as_str()),
        ("mine/dark", "#010203")
    );
    home.write(path, r#"{ "inherits": "mine/dark" }"#);
    assert_eq!(home.read().theme.name, "everforest/dark");
}

#[test]
fn a_config_that_works_is_worth_keeping() {
    let home = Home::new("keep");
    let working_config = r#"{ "theme": "nord/dark" }"#;
    home.config(working_config);
    assert_eq!(home.read().config_to_save(), Some(working_config));
    home.write(".local/state/ostrobar/config.last-good.json", working_config);
    assert_eq!(home.read().config_to_save(), None, "kept already");
    home.config("{ oops");
    let loaded_settings = home.read();
    assert_eq!(
        (
            loaded_settings.config.source(),
            loaded_settings.theme.name.as_str(),
            loaded_settings.config_to_save()
        ),
        (Source::LastGood, "nord/dark", None)
    );
}

#[test]
fn the_folders_are_xdgs_and_the_state_is_our_own() {
    let environment = |name: &str| match name {
        "HOME" => Some("/home/ann".to_owned()),
        "XDG_CONFIG_HOME" => Some("/cfg".to_owned()),
        "XDG_STATE_HOME" => Some("not/absolute".to_owned()),
        _ => None,
    };
    let folders = Folders::new("/usr/share/x".into(), PathBuf::new(), environment).unwrap();
    assert_eq!(folders.user_config(), Path::new("/cfg/ostrobar/config.json"));
    assert_eq!(folders.state, Path::new("/home/ann/.local/state/ostrobar"));
    assert!(Folders::new("/x".into(), PathBuf::new(), |_| None).is_none());
}

#[test]
fn every_file_a_theme_comes_from_is_watched() {
    let home = Home::new("watched");
    home.config(r#"{ "theme": "a", "language": "sv" }"#);
    home.write(".config/ostrobar/themes/a.json", r#"{ "inherits": "b" }"#);
    home.write(".config/ostrobar/themes/b.json", r#"{ "inherits": "everforest/dark" }"#);
    // A theme that inherits from itself through others doesn't make this go on forever.
    home.write(".config/ostrobar/themes/base.json", r#"{ "inherits": "a" }"#);
    let watched_files = home.read().watched_files();
    for user_file in
        ["config.json", "themes/a.json", "themes/b.json", "themes/everforest/dark.json", "themes/base.json"]
    {
        assert!(watched_files.contains(&home.0.join(".config/ostrobar").join(user_file)), "{user_file}");
    }
    for shipped_file in
        ["config.default.json", "themes/everforest/dark.json", "languages/en.json", "languages/sv.json"]
    {
        assert!(watched_files.contains(&repository().join(shipped_file)), "{shipped_file}");
    }
}

#[test]
fn a_theme_for_now_holds_until_the_config_says_another() {
    let home = Home::new("now");
    home.config(r#"{ "theme": "gruvbox/dark", "language": "sv" }"#);
    let mut loaded_settings = home.read();
    let themes = loaded_settings.folders.theme_names();
    assert!(
        themes.len() > 15
            && themes.iter().all(|theme| theme.contains('/'))
            && !themes.contains(&"nope".into())
    );
    loaded_settings.choose_theme_for_now("nord").unwrap();
    assert_eq!(
        (loaded_settings.theme.name.split('/').next(), loaded_settings.theme.is_light),
        (Some("nord"), false)
    );
    loaded_settings.choose_theme_for_now("gruvbox/light").unwrap();
    assert!(loaded_settings.choose_theme_for_now("nope").unwrap_err().contains("everforest/dark"));
    loaded_settings.choose_variant_for_now(false).unwrap();
    assert!(!loaded_settings.theme.is_light && loaded_settings.theme.name.starts_with("gruvbox/"));
    loaded_settings.choose_theme_for_now("rosepine").unwrap();
    loaded_settings.choose_language_for_now("fi").unwrap();
    assert!(
        loaded_settings.choose_language_for_now("xx").is_err()
            && loaded_settings.choose_language_for_now("../sv").is_err()
    );
    assert_eq!(loaded_settings.language.code, "fi");

    // The choices are kept after a restart.
    home.write(".local/state/ostrobar/temporary-choices.json", &loaded_settings.temporary_choices_json());
    let theme_name = loaded_settings.theme.name.clone();
    let mut loaded_settings = home.read();
    assert_eq!((&loaded_settings.theme.name, loaded_settings.language.code.as_str()), (&theme_name, "fi"));
    home.config(r#"{ "theme": "dracula/dark", "language": "sv" }"#);
    loaded_settings.reload();
    assert!(loaded_settings.theme.name.starts_with("dracula") || !loaded_settings.problems.is_empty());
    assert_eq!(loaded_settings.language.code, "fi", "only the one that changed");
    home.config(r#"{ "theme": "gruvbox/dark", "language": "sv" }"#);
    loaded_settings.reload();
    assert_eq!(loaded_settings.theme.name, "gruvbox/dark", "and it doesn't come back");
}

#[derive(Clone, Copy, PartialEq)]
enum ChoiceEvent {
    /// The user chooses the theme "chosen/dark" and the language "fi" for now.
    Chosen,
    ChosenFilesRemoved,
    ChosenFilesBroken,
    ChosenFilesRestored,
    /// The user writes this theme and this language in the config.
    ConfigWritten(&'static str, &'static str),
    Restarted,
}

#[test]
fn the_config_applies_after_a_restart_if_what_was_chosen_for_now_is_gone() {
    let theme_path = |name: &str| format!("shipped/themes/{name}.json");
    let language_path = |code: &str| format!("shipped/languages/{code}.json");
    let states = explore(
        &[
            ChoiceEvent::Chosen,
            ChoiceEvent::ChosenFilesRemoved,
            ChoiceEvent::ChosenFilesBroken,
            ChoiceEvent::ChosenFilesRestored,
            ChoiceEvent::ConfigWritten("own/dark", "sv"),
            ChoiceEvent::ConfigWritten("other/dark", "de"),
            ChoiceEvent::Restarted,
        ],
        |events| {
            let home = Home::new("choices");
            home.write("shipped/config.default.json", r#"{ "theme": "default/dark", "language": "en" }"#);
            for theme in ["default/dark", "own/dark", "other/dark", "chosen/dark"] {
                home.write(&theme_path(theme), "{}");
            }
            for language in ["en", "sv", "de", "fi"] {
                home.write(&language_path(language), "{}");
            }
            let write_config = |(theme, language): (&str, &str)| {
                home.config(&format!(r#"{{ "theme": "{theme}", "language": "{language}" }}"#));
            };
            let folders = Folders { shipped: home.0.join("shipped"), ..home.folders() };
            let mut config = ("own/dark", "sv");
            write_config(config);
            let mut loaded_settings = LoadedSettings::read(folders.clone());
            for event in events {
                match *event {
                    ChoiceEvent::Chosen => {
                        // Both are refused if their files are gone.
                        _ = loaded_settings.choose_theme_for_now("chosen/dark");
                        _ = loaded_settings.choose_language_for_now("fi");
                    }
                    ChoiceEvent::ChosenFilesRemoved => {
                        _ = fs::remove_file(home.0.join(theme_path("chosen/dark")));
                        _ = fs::remove_file(home.0.join(language_path("fi")));
                    }
                    ChoiceEvent::ChosenFilesBroken | ChoiceEvent::ChosenFilesRestored => {
                        let text = if *event == ChoiceEvent::ChosenFilesBroken { "{" } else { "{}" };
                        home.write(&theme_path("chosen/dark"), text);
                        home.write(&language_path("fi"), text);
                    }
                    ChoiceEvent::ConfigWritten(theme, language) => {
                        config = (theme, language);
                        write_config(config);
                    }
                    ChoiceEvent::Restarted => loaded_settings = LoadedSettings::read(folders.clone()),
                }
                // The bar reads the files again when they change, and saves the choices.
                loaded_settings.reload();
                home.write(
                    ".local/state/ostrobar/temporary-choices.json",
                    &loaded_settings.temporary_choices_json(),
                );
            }
            (
                config,
                (loaded_settings.theme.name.clone(), loaded_settings.language.code.clone()),
                loaded_settings.temporary_choices_json(),
                fs::read_to_string(home.0.join(theme_path("chosen/dark"))).ok(),
                events.last() == Some(&ChoiceEvent::Restarted),
            )
        },
    );
    assert_eq!(states.len(), 24);
    for ((config_theme, config_language), (theme, language), _, chosen_file, has_restarted) in
        states.into_keys()
    {
        assert!([config_theme, "chosen/dark"].contains(&theme.as_str()), "{theme} and not {config_theme}");
        assert!([config_language, "fi"].contains(&language.as_str()));
        if has_restarted && chosen_file.as_deref() != Some("{}") {
            assert_eq!((theme.as_str(), language.as_str()), (config_theme, config_language));
        }
    }
}
