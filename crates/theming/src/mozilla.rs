//! Firefox, the browsers that are based on it, and Thunderbird. Their files are in the "chrome" folder of the
//! profile. An app reads them when it starts, or at once if it has the bar's autoconfig. The apps follow a
//! change between light and dark at once, so the files have both the last light theme and the last dark one.

use crate::{
    desk::{Desk, Done, read, write},
    order::Order,
};
use std::path::{Path, PathBuf};

pub struct App {
    pub name: &'static str,
    /// Where the app keeps its profiles. `config` is a folder in the config folder, and `home` is the older
    /// place in the home folder.
    config: &'static str,
    home: &'static str,
    /// The app's folder in `theming/apps/`, and the template with the rules for this app.
    files: &'static str,
    rules: &'static str,
}

const fn app(
    name: &'static str,
    config: &'static str,
    home: &'static str,
    files: &'static str,
    rules: &'static str,
) -> App {
    App { name, config, home, files, rules }
}

pub const FIREFOX: App = app("firefox", "mozilla/firefox", ".mozilla/firefox", "firefox", "firefox.css");
pub const LIBREWOLF: App = app("librewolf", "librewolf/librewolf", ".librewolf", "firefox", "firefox.css");
pub const FLOORP: App = app("floorp", "floorp", ".floorp", "firefox", "firefox.css");
pub const WATERFOX: App = app("waterfox", "waterfox", ".waterfox", "firefox", "firefox.css");
pub const ZEN: App = app("zen", "zen", ".zen", "zen", "zen.css");
pub const THUNDERBIRD: App =
    app("thunderbird", "thunderbird", ".thunderbird", "thunderbird", "thunderbird.css");

pub const ALL: [App; 6] = [FIREFOX, LIBREWOLF, FLOORP, WATERFOX, ZEN, THUNDERBIRD];

impl App {
    fn folders(&self, desk: &Desk) -> [PathBuf; 2] {
        [desk.config.join(self.config), desk.home.join(self.home)]
    }

    /// Whether the app has been started. It makes its profile the first time.
    pub fn was_started(&self, desk: &Desk) -> bool {
        self.folders(desk).iter().any(|folder| folder.join("profiles.ini").exists())
    }
}

const OWN: [(&str, &str); 3] = [
    ("chrome/userChrome.css", "userChrome.css"),
    ("chrome/userContent.css", "userContent.css"),
    ("user.js", "user.js"),
];

pub fn files(app: &App, desk: &Desk, order: Option<&Order>) -> Done {
    let [newer, older] = &app.folders(desk);
    let folder = if newer.join("profiles.ini").exists() { newer } else { older };
    let profile = profile(folder)?;
    let (all, both) =
        (format!("{}.css", app.name), ["dark", "light"].map(|s| format!("{}-{s}.css", app.name)));
    let shipped = desk.templates.join("apps").join(app.files);
    let Some(order) = order else {
        let mut gone = desk.unmake(&[&all, &both[0], &both[1]])?;
        if let Some(profile) = &profile {
            gone |= desk.unlink(&profile.join("chrome/ostrobar.css"), &all)?;
            for (at, file) in OWN {
                gone |= desk.unlink_to(&profile.join(at), &shipped.join(file))?;
            }
        }
        return Ok(gone);
    };
    let Some(profile) = profile else {
        // If the folder doesn't exist, the app isn't installed or has never been started.
        return if folder.is_dir() { Err(format!("no profile in {}", folder.display())) } else { Ok(false) };
    };
    let scheme = order.scheme();
    let (colors, rules) = (desk.fill("mozilla.css", order)?, desk.fill(app.rules, order)?);
    // The rules only apply together with the colours for the same scheme. The other scheme keeps the app's
    // own look until it has had a theme.
    let text = format!(
        "{colors}\n@-moz-document url-prefix(\"chrome:\"), url-prefix(\"about:\") {{\n\
         @media (prefers-color-scheme: {scheme}) {{\n\n{rules}\n}}\n}}\n"
    );
    let mut changed = write(&desk.out.join(format!("{}-{scheme}.css", app.name)), &text)?;
    let parts = both.iter().map(|name| read(&desk.out.join(name))).collect::<Result<Vec<_>, _>>()?;
    changed |= write(&desk.out.join(&all), &parts.join("\n"))?;
    changed |= desk.link(&profile.join("chrome/ostrobar.css"), &all)?;
    // If the user has one of these files of their own, the others are still linked.
    let mut own = Vec::new();
    for (at, file) in OWN {
        match desk.link_to(&profile.join(at), &shipped.join(file)) {
            Ok(new) => changed |= new,
            Err(e) => own.push(e),
        }
    }
    if own.is_empty() { Ok(changed) } else { Err(own.join("; ")) }
}

/// Returns the profile that the app starts with. It is the one in installs.ini, and otherwise the default one
/// in profiles.ini.
fn profile(folder: &Path) -> Result<Option<PathBuf>, String> {
    let (installs, profiles) = (read(&folder.join("installs.ini"))?, read(&folder.join("profiles.ini"))?);
    let mut found = installs.lines().find_map(|line| line.strip_prefix("Default="));
    let mut path = None;
    for line in profiles.lines().filter(|_| found.is_none()) {
        if line.starts_with('[') {
            path = None;
        }
        path = line.strip_prefix("Path=").or(path);
        if line == "Default=1" && path.is_some() {
            found = path;
            break;
        }
    }
    Ok(found.map(|path| folder.join(path)).filter(|path| path.is_dir()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};
    use std::fs;

    fn made(home: &Home) -> PathBuf {
        let folder = home.0.home.join(".mozilla/firefox");
        fs::create_dir_all(folder.join("b.default")).unwrap();
        let profiles =
            "[Profile1]\nName=old\nPath=a.old\n\n[Profile0]\nName=default\nPath=b.default\nDefault=1\n";
        fs::write(folder.join("profiles.ini"), profiles).unwrap();
        folder
    }

    #[test]
    fn the_profile_it_starts_with() {
        let home = Home::new("profile");
        let folder = made(&home);
        assert_eq!(profile(&folder), Ok(Some(folder.join("b.default"))));
        fs::create_dir_all(folder.join("c.release")).unwrap();
        fs::write(folder.join("installs.ini"), "[4F96D1932A9F858E]\nDefault=c.release\nLocked=1\n").unwrap();
        assert_eq!(profile(&folder), Ok(Some(folder.join("c.release"))));
        assert_eq!(profile(&home.1.join("none")), Ok(None));
    }

    #[test]
    fn linked_in_and_taken_out_again() {
        let home = Home::new("firefox");
        let profile = made(&home).join("b.default");
        let (dark, light) = (order("nord/dark", false, "#ff8000"), order("nord/light", true, "#0080ff"));
        assert_eq!(files(&FIREFOX, &home.0, Some(&dark)), Ok(true));
        assert_eq!(files(&FIREFOX, &home.0, Some(&dark)), Ok(false));
        assert_eq!(files(&FIREFOX, &home.0, Some(&light)), Ok(true));
        let css = read(&profile.join("chrome/ostrobar.css")).unwrap();
        for scheme in ["dark", "light"] {
            assert_eq!(
                css.matches(&format!("@media (prefers-color-scheme: {scheme})")).count(),
                2,
                "colours and rules"
            );
        }
        assert_eq!(css.matches('{').count(), css.matches('}').count());
        assert!(OWN.iter().all(|(at, _)| profile.join(at).is_file()), "the links go somewhere");
        assert_eq!(files(&FIREFOX, &home.0, None), Ok(true));
        assert!(OWN.iter().all(|(at, _)| !profile.join(at).is_symlink()));
        assert_eq!(files(&FIREFOX, &home.0, None), Ok(false));
    }

    #[test]
    fn the_users_own_file_stays_and_the_rest_comes() {
        let home = Home::new("ownchrome");
        let profile = made(&home).join("b.default");
        fs::create_dir_all(profile.join("chrome")).unwrap();
        fs::write(profile.join("chrome/userChrome.css"), "mine").unwrap();
        assert!(files(&FIREFOX, &home.0, Some(&order("nord/dark", false, "#ff8000"))).is_err());
        assert_eq!(read(&profile.join("chrome/userChrome.css")), Ok("mine".into()));
        assert!(profile.join("user.js").is_symlink());
        assert_eq!(files(&ZEN, &home.0, Some(&order("nord/dark", false, "#ff8000"))), Ok(false), "not there");
    }
}
