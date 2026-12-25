//! Tests that packaging/arch/PKGBUILD has a package for each pill, with the dependencies that the pill's
//! config names.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::json_text;
use std::{fs, path::Path};

/// These pills have no package of their own. Two are templates for people who write pills, and the settings
/// pill is in the bar's own package.
const PILLS_WITHOUT_PACKAGE: [&str; 3] = ["example", "pythonExample", "settings"];

#[test]
fn every_pill_has_its_package() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pkgbuild = fs::read_to_string(repository.join("packaging/arch/PKGBUILD")).unwrap();
    let mut package_count = 0;
    for folder in
        fs::read_dir(repository.join("pills")).unwrap().flatten().filter(|entry| entry.path().is_dir())
    {
        let name = folder.file_name().into_string().unwrap();
        if PILLS_WITHOUT_PACKAGE.contains(&name.as_str()) {
            continue;
        }
        let config_name = format!("{}{}Config.json", name[..1].to_uppercase(), &name[1..]);
        let config =
            json_text::read_json(&fs::read_to_string(folder.path().join(config_name)).unwrap()).unwrap();
        let dependencies = config.get("dependencies").and_then(|list| list.as_array()).into_iter().flatten();
        let dependency_list: String =
            dependencies.map(|dependency| format!(" {}", dependency.as_str().unwrap())).collect();
        let package = format!("ostrobar-{}", name.to_lowercase());
        let package_function = pkgbuild
            .split_once(&format!("\npackage_{package}() {{"))
            .map(|(_, rest)| rest.split_once("\n}").unwrap().0);
        let package_function =
            package_function.unwrap_or_else(|| panic!("no {package}: run packaging/arch/make.py"));
        assert!(pkgbuild.contains(&format!("\n  {package}\n")), "{package} isn't in pkgname");
        let depends_line = format!("depends=(\"ostrobar=$pkgver-$pkgrel\"{dependency_list})");
        assert!(
            package_function.contains(&depends_line),
            "{package} needs{dependency_list}: run packaging/arch/make.py"
        );
        assert!(package_function.contains(&format!("_pill {name}")));
        package_count += 1;
    }
    assert_eq!(
        pkgbuild.matches("\npackage_ostrobar-").count(),
        package_count,
        "one is gone: run packaging/arch/make.py"
    );
}
