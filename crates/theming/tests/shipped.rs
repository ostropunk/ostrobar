//! Tests that the bar's own themes work in all of the bar's own templates.
#![allow(clippy::unwrap_used)]

use ostrobar_core::{folders::Folders, loaded_settings::LoadedSettings};
use ostrobar_theming::theme_request::ThemeRequest;
use std::{fs, path::Path};

#[test]
fn every_theme_fills_every_template() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fake_environment = |name: &str| (name == "HOME").then(|| "/nonexistent".to_owned());
    let folders = Folders::new(repo.clone(), repo, fake_environment).unwrap();
    let (themes, templates) = (folders.theme_names(), folders.theme_templates_folder());
    let mut loaded_settings = LoadedSettings::read(folders);
    assert!(themes.len() > 5);
    // Names that hyprlock's template uses, but which don't come from the theme.
    let lock_values = ["password", "layout", "date"].map(|name| (name, "x"));
    for theme in themes {
        loaded_settings.choose_theme_for_now(&theme).unwrap();
        let theme_request: ThemeRequest =
            serde_json::from_value(loaded_settings.theme_for_apps(Some("/snow.png"))).unwrap();
        assert_eq!(theme_request.wallpaper.from_automation.as_deref(), Some("/snow.png"));
        assert_eq!(
            (theme_request.theme.as_str(), theme_request.light),
            (theme.as_str(), loaded_settings.theme.is_light)
        );
        assert_eq!(
            (theme_request.password_label.as_str(), theme_request.long_date.as_str()),
            ("Password", "dddd, d MMMM yyyy")
        );
        assert!(
            theme_request.wallpaper.theme["url"].is_string() || theme.starts_with("highcontrast"),
            "{theme}"
        );
        assert_eq!(
            (theme_request.login["welcome"].as_str(), theme_request.login["textLogin"].as_str()),
            ("Welcome, buddy!", "Log in")
        );
        assert!(!theme_request.is_app_themed("cursor") && theme_request.is_app_themed("wallpaper"));
        assert!(
            theme_request.font() != "Sans" && theme_request.icons() != "hicolor",
            "its \"desktop\" is known"
        );
        for template in
            fs::read_dir(&templates).unwrap().flatten().map(|file| file.path()).filter(|path| path.is_file())
        {
            let filled =
                theme_request.fill_template_with(&fs::read_to_string(&template).unwrap(), &lock_values);
            assert!(
                filled.as_ref().is_ok_and(|text| !text.contains("{{")),
                "{theme} {}: {filled:?}",
                template.display()
            );
        }
    }
}
