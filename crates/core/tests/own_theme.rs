//! Tests a theme that the user is making, and saving it.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::{folders::Folders, own_theme, setup::Setup, text, theme::Rgb};
use ostrobar_protocol::look::COLORS;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn folders(home: &Path) -> Folders {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Folders::new(shipped, PathBuf::new(), |name| (name == "HOME").then(|| home.display().to_string()))
        .unwrap()
}

fn colors(color: &str) -> Json {
    COLORS.into_iter().filter(|name| *name != "clear").map(|name| (name.to_owned(), json!(color))).collect()
}

#[test]
fn it_is_worn_before_there_is_a_file() {
    let mut setup = Setup::read(folders(Path::new("/nowhere")));
    let (name, before) = (setup.theme.name.clone(), setup.theme.clone());
    let worn = own_theme::preview(&json!({ "light": true, "colors": { "bg": "#FFF0E0" } })).unwrap();
    setup.try_on(Some(worn));
    assert_eq!((setup.theme.role("bg"), setup.theme.light), (Rgb(255, 240, 224), true));
    assert_eq!(
        (setup.theme.role("text"), &setup.theme.name),
        (before.role("text"), &name),
        "the rest is the theme's"
    );
    setup.again();
    assert_eq!(setup.theme.role("bg"), Rgb(255, 240, 224), "also when the files are read again");
    assert_eq!(setup.for_apps(None)["colors"]["bg"], "#fff0e0");
    setup.try_on(None);
    assert_eq!(setup.theme, before);

    for wrong in [json!({}), json!({ "colors": { "bg": "red" } }), json!({ "colors": { "sky": "#000000" } })]
    {
        assert!(own_theme::preview(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn it_is_kept_as_one_of_the_users() {
    let home = std::env::temp_dir().join(format!("ostrobar-own-theme-{}", std::process::id()));
    let folders = folders(&home);
    let made = json!({ "base": "#83c092", "harmony": "triadic" });
    let spec = |name: &str, light| json!({ "name": name, "light": light, "made": made, "colors": colors("#2D353B") });
    let (name, path, written) = own_theme::file(&folders, &spec("Moss & \"Stone\"", false)).unwrap();
    assert_eq!((name.as_str(), &path), ("moss-stone/dark", &folders.theme("moss-stone/dark")[0]));
    let file = text::read(&written).unwrap_or_else(|_| panic!("it can't be read: {written}"));
    assert_eq!(
        (&file["name"], &file["variant"], &file["inherits"]),
        (&json!("Moss & \"Stone\""), &json!("Dark"), &json!("base"))
    );
    assert_eq!((&file["made"], &file["colors"]), (&made, &colors("#2d353b")));
    let light = own_theme::file(&folders, &spec("Moss & Stone", true)).unwrap();
    assert_eq!(light.0, "moss-stone/light");

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, written).unwrap();
    let mut setup = Setup::read(folders.clone());
    setup.wear("moss-stone/dark").unwrap();
    assert_eq!((setup.theme.role("accent"), setup.theme.light), (Rgb(0x2d, 0x35, 0x3b), false));
    std::fs::remove_dir_all(&home).unwrap();

    let why = |spec: Json| own_theme::file(&folders, &spec).unwrap_err();
    assert_eq!(why(spec(" ** ", false)), own_theme::NO_NAME);
    assert_eq!(why(spec("../..", false)), own_theme::NO_NAME);
    assert_eq!(why(spec("Everforest", false)), own_theme::THE_BARS);
    assert!(why(json!({ "name": "Half", "colors": { "bg": "#000000" } })).contains("no \""));
}
