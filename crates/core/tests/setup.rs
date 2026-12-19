//! The files as they are on disk: what comes with the bar, and what a user's folder does to it.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{config::Source, folders::Folders, setup::Setup, text};
use ostrobar_protocol::look::{COLORS, Color};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A home folder of its own, gone after the test.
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
        Folders::new(shipped(), PathBuf::new(), |name| (name == "HOME").then(|| self.0.display().to_string()))
            .unwrap()
    }

    fn read(&self) -> Setup {
        Setup::read(self.folders())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn keys(setup: &Setup) -> Vec<&str> {
    setup.problems.iter().map(|p| p.key).collect()
}

fn files(folder: &str) -> Vec<PathBuf> {
    let list = |p: PathBuf| fs::read_dir(p).unwrap().map(|f| f.unwrap().path()).collect::<Vec<_>>();
    let all = list(shipped().join(folder));
    let within = all.iter().filter(|p| p.is_dir()).flat_map(|p| list(p.clone()));
    all.iter().cloned().chain(within).filter(|p| p.extension().is_some_and(|e| e == "json")).collect()
}

#[test]
fn a_new_user_gets_the_defaults() {
    let home = Home::new("new");
    let setup = home.read();
    assert_eq!((setup.config.source(), setup.theme.name.as_str()), (Source::Defaults, "everforest/dark"));
    assert_eq!((setup.language.code.as_str(), keys(&setup)), ("en", vec![]));
    assert_eq!((setup.config.bars("DP-1").len(), setup.to_keep()), (1, None));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0, "nothing is written");
}

#[test]
fn every_theme_has_every_colour_and_can_be_made_readable() {
    let home = Home::new("themes");
    let themes = files("themes");
    assert!(themes.len() > 15);
    for path in themes.iter().filter(|p| !p.ends_with("base.json")) {
        let name = format!(
            "{}/{}",
            path.parent().unwrap().file_name().unwrap().display(),
            path.file_stem().unwrap().display()
        );
        home.config(&format!(r#"{{ "theme": "{name}", "contrast": "readable" }}"#));
        let theme = home.read().theme;
        assert_eq!(theme.name, name);
        for color in COLORS.iter().filter(|c| **c != "clear") {
            assert_ne!(theme.role(color).hex(), "#ff00ff", "{name}: {color}");
        }
        for surface in ["bg", "bgRaised", "bgHigh"] {
            assert!(theme.role("textFaint").contrast(theme.role(surface)) >= 4.5, "{name} on {surface}");
        }
        let (ground, ink) = theme.tint(&Color::theme("yellow"));
        assert!(ink.contrast(ground) >= 4.5, "{name}: a tab in a colour of its own");
        assert!(theme.icon("bell").is_some(), "{name}: the icons it inherits");
    }
}

#[test]
fn every_language_reads_and_english_has_what_the_bar_says() {
    for path in files("languages") {
        let file = text::read(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(
            file["locale"].is_string() && file["decimal"].is_string() && file["text"]["close"].is_string(),
            "{path:?}"
        );
    }
    let english = text::read(&fs::read_to_string(shipped().join("languages/en.json")).unwrap()).unwrap();
    // every key named in the crate's source
    let mut seen = 0;
    for file in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap() {
        let source = fs::read_to_string(file.unwrap().path()).unwrap();
        for key in source.split('"').filter(|w| w.starts_with("problem.") && !w.contains(char::is_whitespace))
        {
            assert!(english["text"][key].is_string(), "{key}");
            seen += 1;
        }
    }
    assert!(seen >= 6, "{seen}");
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
    assert_eq!(theme.role("bg").hex(), "#010203");
    assert!(
        theme.role("text").hex() != "#ff00ff" && theme.icon("bell").is_some(),
        "through gruvbox to the base"
    );
}

#[test]
fn what_is_not_there_is_said_and_the_bar_goes_on() {
    let home = Home::new("missing");
    home.config("{\n \"theme\": \"nope/dark\",\n \"language\": \"xx\" }");
    let mut setup = home.read();
    assert_eq!(keys(&setup), ["problem.no_language", "problem.no_theme"]);
    assert_eq!(
        (setup.problems[1].line, setup.theme.name.as_str(), setup.language.code.as_str()),
        (Some(2), "everforest/dark", "en")
    );
    assert!(setup.language.problem(&setup.problems[1]).contains("nope/dark"));

    home.config(r#"{ "theme": "nord/dark", "language": "sv" }"#);
    setup.again();
    assert_eq!(
        (setup.theme.name.as_str(), setup.language.code.as_str(), keys(&setup)),
        ("nord/dark", "sv", vec![])
    );
    // now wrong again: the ones that are on stay
    home.config(r#"{ "theme": "../../etc/x", "language": "../en" }"#);
    setup.again();
    assert_eq!((setup.theme.name.as_str(), setup.language.code.as_str()), ("nord/dark", "sv"));
    assert_eq!(setup.language.t("close", &[]), "Stäng");
}

#[test]
fn a_broken_theme_keeps_its_look_and_a_circle_ends() {
    let home = Home::new("broken");
    let path = ".config/ostrobar/themes/mine/dark.json";
    home.write(path, r##"{ "inherits": "base", "colors": { "bg": "#010203" } }"##);
    home.config(r#"{ "theme": "mine/dark" }"#);
    let mut setup = home.read();
    home.write(path, r##"{ "inherits": "base", "colors": { "bg": "##);
    setup.again();
    assert_eq!((setup.theme.name.as_str(), setup.theme.role("bg").hex().as_str()), ("mine/dark", "#010203"));
    home.write(path, r#"{ "inherits": "mine/dark" }"#);
    assert_eq!(home.read().theme.name, "everforest/dark");
}

#[test]
fn a_config_that_works_is_worth_keeping() {
    let home = Home::new("keep");
    let good = r#"{ "theme": "nord/dark" }"#;
    home.config(good);
    assert_eq!(home.read().to_keep(), Some(good));
    home.write(".local/state/ostrobar-rs/config.last-good.json", good);
    assert_eq!(home.read().to_keep(), None, "kept already");
    home.config("{ oops");
    let setup = home.read();
    assert_eq!(
        (setup.config.source(), setup.theme.name.as_str(), setup.to_keep()),
        (Source::LastGood, "nord/dark", None)
    );
}

#[test]
fn the_folders_are_xdgs_and_the_state_is_our_own() {
    let env = |name: &str| match name {
        "HOME" => Some("/home/ann".to_owned()),
        "XDG_CONFIG_HOME" => Some("/cfg".to_owned()),
        "XDG_STATE_HOME" => Some("not/absolute".to_owned()),
        _ => None,
    };
    let folders = Folders::new("/usr/share/x".into(), PathBuf::new(), env).unwrap();
    assert_eq!(folders.user_config(), Path::new("/cfg/ostrobar/config.json"));
    assert_eq!(folders.state, Path::new("/home/ann/.local/state/ostrobar-rs"));
    assert!(Folders::new("/x".into(), PathBuf::new(), |_| None).is_none());
}

#[test]
fn every_file_a_theme_comes_from_is_watched() {
    let home = Home::new("watched");
    home.config(r#"{ "theme": "a", "language": "sv" }"#);
    home.write(".config/ostrobar/themes/a.json", r#"{ "inherits": "b" }"#);
    home.write(".config/ostrobar/themes/b.json", r#"{ "inherits": "everforest/dark" }"#);
    // (a circle ends)
    home.write(".config/ostrobar/themes/base.json", r#"{ "inherits": "a" }"#);
    let watched = home.read().files();
    for own in
        ["config.json", "themes/a.json", "themes/b.json", "themes/everforest/dark.json", "themes/base.json"]
    {
        assert!(watched.contains(&home.0.join(".config/ostrobar").join(own)), "{own}");
    }
    for ours in
        ["config.default.json", "themes/everforest/dark.json", "languages/en.json", "languages/sv.json"]
    {
        assert!(watched.contains(&shipped().join(ours)), "{ours}");
    }
}

#[test]
fn a_theme_for_now_holds_until_the_config_says_another() {
    let home = Home::new("now");
    home.config(r#"{ "theme": "gruvbox/dark", "language": "sv" }"#);
    let mut setup = home.read();
    let themes = setup.folders.themes();
    assert!(themes.len() > 15 && themes.iter().all(|t| t.contains('/')) && !themes.contains(&"nope".into()));
    setup.wear("nord").unwrap();
    assert_eq!((setup.theme.name.split('/').next(), setup.theme.light), (Some("nord"), false));
    setup.wear("gruvbox/light").unwrap();
    assert!(setup.wear("nope").unwrap_err().contains("everforest/dark"));
    setup.wear_light(false).unwrap();
    assert!(!setup.theme.light && setup.theme.name.starts_with("gruvbox/"));
    setup.wear("rosepine").unwrap();
    setup.speak("fi").unwrap();
    assert!(setup.speak("xx").is_err() && setup.speak("../sv").is_err());
    assert_eq!(setup.language.code, "fi");

    // kept over a restart
    home.write(".local/state/ostrobar-rs/now.json", &setup.now());
    let worn = setup.theme.name.clone();
    let mut setup = home.read();
    assert_eq!((&setup.theme.name, setup.language.code.as_str()), (&worn, "fi"));
    home.config(r#"{ "theme": "dracula/dark", "language": "sv" }"#);
    setup.again();
    assert!(setup.theme.name.starts_with("dracula") || !setup.problems.is_empty());
    assert_eq!(setup.language.code, "fi", "only the one that changed");
    home.config(r#"{ "theme": "gruvbox/dark", "language": "sv" }"#);
    setup.again();
    assert_eq!(setup.theme.name, "gruvbox/dark", "and it doesn't come back");
}
