//! Tests that the bar's own themes work in all of the bar's own templates.
#![allow(clippy::unwrap_used)]

use ostrobar_core::{folders::Folders, setup::Setup};
use ostrobar_theming::order::Order;
use std::{fs, path::Path};

#[test]
fn every_theme_fills_every_template() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nowhere = |name: &str| (name == "HOME").then(|| "/nonexistent".to_owned());
    let folders = Folders::new(shipped.clone(), shipped, nowhere).unwrap();
    let (themes, templates) = (folders.themes(), folders.templates());
    let mut setup = Setup::read(folders);
    assert!(themes.len() > 5);
    // Names that hyprlock's template uses, but which don't come from the theme.
    let lock = ["password", "layout", "date"].map(|name| (name, "x"));
    for theme in themes {
        setup.wear(&theme).unwrap();
        let order: Order = serde_json::from_value(setup.for_apps(None)).unwrap();
        assert_eq!((order.theme.as_str(), order.light), (theme.as_str(), setup.theme.light));
        assert_eq!((order.password.as_str(), order.long_date.as_str()), ("Password", "dddd, d MMMM yyyy"));
        assert!(order.wallpaper.theme["url"].is_string() || theme.starts_with("highcontrast"), "{theme}");
        assert_eq!(
            (order.login["welcome"].as_str(), order.login["textLogin"].as_str()),
            ("Welcome, buddy!", "Log in")
        );
        assert!(!order.follows("cursor") && order.follows("wallpaper"));
        assert!(order.font() != "Sans" && order.icons() != "hicolor", "its \"desktop\" is known");
        for template in
            fs::read_dir(&templates).unwrap().flatten().map(|file| file.path()).filter(|path| path.is_file())
        {
            let filled = order.fill_with(&fs::read_to_string(&template).unwrap(), &lock);
            assert!(
                filled.as_ref().is_ok_and(|text| !text.contains("{{")),
                "{theme} {}: {filled:?}",
                template.display()
            );
        }
    }
}
