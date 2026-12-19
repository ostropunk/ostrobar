//! The bar's own themes, in the bar's own templates.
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
    for theme in themes {
        setup.wear(&theme).unwrap();
        let order: Order = serde_json::from_value(setup.for_apps()).unwrap();
        assert_eq!((order.theme.as_str(), order.light), (theme.as_str(), setup.theme.light));
        assert!(order.font() != "Sans" && order.icons() != "hicolor", "its \"desktop\" is known");
        for template in fs::read_dir(&templates).unwrap().flatten().map(|file| file.path()) {
            let filled = order.fill(&fs::read_to_string(&template).unwrap());
            assert!(
                filled.as_ref().is_ok_and(|text| !text.contains("{{")),
                "{theme} {}: {filled:?}",
                template.display()
            );
        }
    }
}
