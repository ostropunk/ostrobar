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

fn all_colors_as(color: &str) -> Json {
    COLORS.into_iter().filter(|name| *name != "clear").map(|name| (name.to_owned(), json!(color))).collect()
}

#[test]
fn it_is_worn_before_there_is_a_file() {
    let mut setup = Setup::read(folders(Path::new("/nowhere")));
    let (name, theme_before) = (setup.theme.name.clone(), setup.theme.clone());
    let preview = own_theme::read_preview(&json!({ "light": true, "colors": { "bg": "#FFF0E0" } })).unwrap();
    setup.set_theme_preview(Some(preview));
    assert_eq!((setup.theme.color_named("bg"), setup.theme.is_light), (Rgb(255, 240, 224), true));
    assert_eq!(
        (setup.theme.color_named("text"), &setup.theme.name),
        (theme_before.color_named("text"), &name),
        "the rest is the theme's"
    );
    setup.reload();
    assert_eq!(setup.theme.color_named("bg"), Rgb(255, 240, 224), "also when the files are read again");
    assert_eq!(setup.theme_for_apps(None)["colors"]["bg"], "#fff0e0");
    setup.set_theme_preview(None);
    assert_eq!(setup.theme, theme_before);

    for invalid_preview in
        [json!({}), json!({ "colors": { "bg": "red" } }), json!({ "colors": { "sky": "#000000" } })]
    {
        assert!(own_theme::read_preview(&invalid_preview).is_err(), "{invalid_preview}");
    }
}

#[test]
fn it_is_kept_as_one_of_the_users() {
    let home = std::env::temp_dir().join(format!("ostrobar-own-theme-{}", std::process::id()));
    let folders = folders(&home);
    let recipe = json!({ "base": "#83c092", "harmony": "triadic" });
    let theme_data = |name: &str, light| json!({ "name": name, "light": light, "made": recipe, "colors": all_colors_as("#2D353B") });
    let (name, path, file_text) =
        own_theme::build_theme_file(&folders, &theme_data("Moss & \"Stone\"", false)).unwrap();
    assert_eq!((name.as_str(), &path), ("moss-stone/dark", &folders.theme_files("moss-stone/dark")[0]));
    let file = text::read_json(&file_text).unwrap_or_else(|_| panic!("it can't be read: {file_text}"));
    assert_eq!(
        (&file["name"], &file["variant"], &file["inherits"]),
        (&json!("Moss & \"Stone\""), &json!("Dark"), &json!("base"))
    );
    assert_eq!((&file["made"], &file["colors"]), (&recipe, &all_colors_as("#2d353b")));
    let light_theme = own_theme::build_theme_file(&folders, &theme_data("Moss & Stone", true)).unwrap();
    assert_eq!(light_theme.0, "moss-stone/light");

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, file_text).unwrap();
    let mut setup = Setup::read(folders.clone());
    setup.choose_theme_for_now("moss-stone/dark").unwrap();
    assert_eq!((setup.theme.color_named("accent"), setup.theme.is_light), (Rgb(0x2d, 0x35, 0x3b), false));
    std::fs::remove_dir_all(&home).unwrap();

    let save_problem = |spec: Json| own_theme::build_theme_file(&folders, &spec).unwrap_err();
    assert_eq!(save_problem(theme_data(" ** ", false)), own_theme::REASON_NO_NAME);
    assert_eq!(save_problem(theme_data("../..", false)), own_theme::REASON_NO_NAME);
    assert_eq!(save_problem(theme_data("Everforest", false)), own_theme::REASON_BUILT_IN);
    assert!(save_problem(json!({ "name": "Half", "colors": { "bg": "#000000" } })).contains("no \""));
}
