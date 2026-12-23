//! Tests that packaging/arch/PKGBUILD has a package for each pill, with the dependencies that the pill's
//! config names.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::text;
use std::{fs, path::Path};

/// These pills have no package of their own. Two are templates for people who write pills, and the settings
/// pill is in the bar's own package.
const NONE_OF_THEIR_OWN: [&str; 3] = ["example", "pythonExample", "settings"];

#[test]
fn every_pill_has_its_package() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let made = fs::read_to_string(repo.join("packaging/arch/PKGBUILD")).unwrap();
    let mut found = 0;
    for folder in fs::read_dir(repo.join("pills")).unwrap().flatten().filter(|f| f.path().is_dir()) {
        let name = folder.file_name().into_string().unwrap();
        if NONE_OF_THEIR_OWN.contains(&name.as_str()) {
            continue;
        }
        let file = format!("{}{}Config.json", name[..1].to_uppercase(), &name[1..]);
        let about = text::read(&fs::read_to_string(folder.path().join(file)).unwrap()).unwrap();
        let needs = about.get("dependencies").and_then(|all| all.as_array()).into_iter().flatten();
        let needs: String = needs.map(|one| format!(" {}", one.as_str().unwrap())).collect();
        let package = format!("ostrobar-{}", name.to_lowercase());
        let its = made
            .split_once(&format!("\npackage_{package}() {{"))
            .map(|(_, its)| its.split_once("\n}").unwrap().0);
        let its = its.unwrap_or_else(|| panic!("no {package}: run packaging/arch/make.py"));
        assert!(made.contains(&format!("\n  {package}\n")), "{package} isn't in pkgname");
        let depends = format!("depends=(\"ostrobar=$pkgver-$pkgrel\"{needs})");
        assert!(its.contains(&depends), "{package} needs{needs}: run packaging/arch/make.py");
        assert!(its.contains(&format!("_pill {name}")));
        found += 1;
    }
    assert_eq!(made.matches("\npackage_ostrobar-").count(), found, "one is gone: run packaging/arch/make.py");
}
