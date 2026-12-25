//! Firefox, the browsers that are based on it, and Thunderbird. Their files are in the "chrome" folder of the
//! profile. An app reads them when it starts, or at once if it has the bar's autoconfig. The apps follow a
//! change between light and dark at once, so the files have both the last light theme and the last dark one.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, write_if_changed},
    theme_request::ThemeRequest,
};
use std::path::{Path, PathBuf};

pub struct MozillaApp {
    pub name: &'static str,
    /// Where the app keeps its profiles. `config_folder` is in the config folder, and `home_folder` is the older
    /// place in the home folder.
    config_folder: &'static str,
    home_folder: &'static str,
    /// The app's folder in `theming/apps/`, and the template with the rules for this app.
    shipped_folder: &'static str,
    rules_template: &'static str,
}

const fn mozilla_app(
    name: &'static str,
    config_folder: &'static str,
    home_folder: &'static str,
    shipped_folder: &'static str,
    rules_template: &'static str,
) -> MozillaApp {
    MozillaApp { name, config_folder, home_folder, shipped_folder, rules_template }
}

pub const FIREFOX: MozillaApp =
    mozilla_app("firefox", "mozilla/firefox", ".mozilla/firefox", "firefox", "firefox.css");
pub const LIBREWOLF: MozillaApp =
    mozilla_app("librewolf", "librewolf/librewolf", ".librewolf", "firefox", "firefox.css");
pub const FLOORP: MozillaApp = mozilla_app("floorp", "floorp", ".floorp", "firefox", "firefox.css");
pub const WATERFOX: MozillaApp = mozilla_app("waterfox", "waterfox", ".waterfox", "firefox", "firefox.css");
pub const ZEN: MozillaApp = mozilla_app("zen", "zen", ".zen", "zen", "zen.css");
pub const THUNDERBIRD: MozillaApp =
    mozilla_app("thunderbird", "thunderbird", ".thunderbird", "thunderbird", "thunderbird.css");

pub const ALL: [MozillaApp; 6] = [FIREFOX, LIBREWOLF, FLOORP, WATERFOX, ZEN, THUNDERBIRD];

impl MozillaApp {
    fn profile_folders(&self, desk: &Desk) -> [PathBuf; 2] {
        [desk.config.join(self.config_folder), desk.home.join(self.home_folder)]
    }

    /// Whether the app has been started. It makes its profile the first time.
    pub fn was_started(&self, desk: &Desk) -> bool {
        self.profile_folders(desk).iter().any(|folder| folder.join("profiles.ini").exists())
    }
}

const PROFILE_FILES: [(&str, &str); 3] = [
    ("chrome/userChrome.css", "userChrome.css"),
    ("chrome/userContent.css", "userContent.css"),
    ("user.js", "user.js"),
];

pub fn update_files(app: &MozillaApp, desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let [newer, older] = &app.profile_folders(desk);
    let folder = if newer.join("profiles.ini").exists() { newer } else { older };
    let found_profile = default_profile(folder)?;
    let (combined_file, scheme_files) = (
        format!("{}.css", app.name),
        ["dark", "light"].map(|scheme_name| format!("{}-{scheme_name}.css", app.name)),
    );
    let shipped_files = desk.templates.join("apps").join(app.shipped_folder);
    let Some(theme_request) = theme_request else {
        let mut is_removed = desk.remove_files(&[&combined_file, &scheme_files[0], &scheme_files[1]])?;
        if let Some(profile) = &found_profile {
            is_removed |= desk.unlink(&profile.join("chrome/ostrobar.css"), &combined_file)?;
            for (link_path, file) in PROFILE_FILES {
                is_removed |= desk.unlink_to(&profile.join(link_path), &shipped_files.join(file))?;
            }
        }
        return Ok(is_removed);
    };
    let Some(profile) = found_profile else {
        // If the folder doesn't exist, the app isn't installed or has never been started.
        return if folder.is_dir() { Err(format!("no profile in {}", folder.display())) } else { Ok(false) };
    };
    let scheme = theme_request.light_or_dark();
    let (colors, rules) = (
        desk.fill_template("mozilla.css", theme_request)?,
        desk.fill_template(app.rules_template, theme_request)?,
    );
    // The rules only apply together with the colours for the same scheme. The other scheme keeps the app's
    // own look until it has had a theme.
    let text = format!(
        "{colors}\n@-moz-document url-prefix(\"chrome:\"), url-prefix(\"about:\") {{\n\
         @media (prefers-color-scheme: {scheme}) {{\n\n{rules}\n}}\n}}\n"
    );
    let mut changed = write_if_changed(&desk.output.join(format!("{}-{scheme}.css", app.name)), &text)?;
    let parts = scheme_files
        .iter()
        .map(|name| read_or_empty(&desk.output.join(name)))
        .collect::<Result<Vec<_>, _>>()?;
    changed |= write_if_changed(&desk.output.join(&combined_file), &parts.join("\n"))?;
    changed |= desk.link(&profile.join("chrome/ostrobar.css"), &combined_file)?;
    // If the user has one of these files of their own, the others are still linked.
    let mut own_file_problems = Vec::new();
    for (link_path, file) in PROFILE_FILES {
        match desk.link_to(&profile.join(link_path), &shipped_files.join(file)) {
            Ok(is_new) => changed |= is_new,
            Err(e) => own_file_problems.push(e),
        }
    }
    if own_file_problems.is_empty() { Ok(changed) } else { Err(own_file_problems.join("; ")) }
}

/// Returns the profile that the app starts with. It is the one in installs.ini, and otherwise the default one
/// in profiles.ini.
fn default_profile(folder: &Path) -> Result<Option<PathBuf>, String> {
    let (installs, profiles) =
        (read_or_empty(&folder.join("installs.ini"))?, read_or_empty(&folder.join("profiles.ini"))?);
    let mut profile_path = installs.lines().find_map(|line| line.strip_prefix("Default="));
    let mut path = None;
    for line in profiles.lines().filter(|_| profile_path.is_none()) {
        if line.starts_with('[') {
            path = None;
        }
        path = line.strip_prefix("Path=").or(path);
        if line == "Default=1" && path.is_some() {
            profile_path = path;
            break;
        }
    }
    Ok(profile_path.map(|path| folder.join(path)).filter(|path| path.is_dir()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};
    use std::fs;

    fn make_profiles(home: &TestHome) -> PathBuf {
        let folder = home.desk.home.join(".mozilla/firefox");
        fs::create_dir_all(folder.join("b.default")).unwrap();
        let profiles =
            "[Profile1]\nName=old\nPath=a.old\n\n[Profile0]\nName=default\nPath=b.default\nDefault=1\n";
        fs::write(folder.join("profiles.ini"), profiles).unwrap();
        folder
    }

    #[test]
    fn the_default_profile_is_found() {
        let home = TestHome::new("profile");
        let folder = make_profiles(&home);
        assert_eq!(default_profile(&folder), Ok(Some(folder.join("b.default"))));
        fs::create_dir_all(folder.join("c.release")).unwrap();
        fs::write(folder.join("installs.ini"), "[4F96D1932A9F858E]\nDefault=c.release\nLocked=1\n").unwrap();
        assert_eq!(default_profile(&folder), Ok(Some(folder.join("c.release"))));
        assert_eq!(default_profile(&home.folder.join("none")), Ok(None));
    }

    #[test]
    fn files_are_linked_and_unlinked() {
        let home = TestHome::new("firefox");
        let profile = make_profiles(&home).join("b.default");
        let (dark_order, light_order) = (
            sample_theme_request("nord/dark", false, "#ff8000"),
            sample_theme_request("nord/light", true, "#0080ff"),
        );
        assert_eq!(update_files(&FIREFOX, &home.desk, Some(&dark_order)), Ok(true));
        assert_eq!(update_files(&FIREFOX, &home.desk, Some(&dark_order)), Ok(false));
        assert_eq!(update_files(&FIREFOX, &home.desk, Some(&light_order)), Ok(true));
        let css = read_or_empty(&profile.join("chrome/ostrobar.css")).unwrap();
        for scheme in ["dark", "light"] {
            assert_eq!(
                css.matches(&format!("@media (prefers-color-scheme: {scheme})")).count(),
                2,
                "colours and rules"
            );
        }
        assert_eq!(css.matches('{').count(), css.matches('}').count());
        assert!(
            PROFILE_FILES.iter().all(|(link_path, _)| profile.join(link_path).is_file()),
            "the links go somewhere"
        );
        assert_eq!(update_files(&FIREFOX, &home.desk, None), Ok(true));
        assert!(PROFILE_FILES.iter().all(|(link_path, _)| !profile.join(link_path).is_symlink()));
        assert_eq!(update_files(&FIREFOX, &home.desk, None), Ok(false));
    }

    #[test]
    fn the_users_own_file_stays_and_the_rest_is_linked() {
        let home = TestHome::new("ownchrome");
        let profile = make_profiles(&home).join("b.default");
        fs::create_dir_all(profile.join("chrome")).unwrap();
        fs::write(profile.join("chrome/userChrome.css"), "mine").unwrap();
        assert!(
            update_files(&FIREFOX, &home.desk, Some(&sample_theme_request("nord/dark", false, "#ff8000")))
                .is_err()
        );
        assert_eq!(read_or_empty(&profile.join("chrome/userChrome.css")), Ok("mine".into()));
        assert!(profile.join("user.js").is_symlink());
        assert_eq!(
            update_files(&ZEN, &home.desk, Some(&sample_theme_request("nord/dark", false, "#ff8000"))),
            Ok(false),
            "not there"
        );
    }
}
