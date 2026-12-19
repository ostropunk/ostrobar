//! The login screen (`theming/apps/sddm`, installed with sudo by its install.sh): the theme's colours, the bar's font and
//! corners, its words, and a copy of the wallpaper, as it can't read the user's home. Read at its next start.

use crate::{
    desk::{Desk, Done, remove, write},
    order::Order,
};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

/// The user's, made by install.sh; the login screen's own folder links to the file in it.
const FOLDER: &str = "/var/lib/ostrobar-sddm";
const CONF: &str = "theme.conf.user";
const PICTURE: &str = "background";
const COLORS: [&str; 10] =
    ["bg", "bgRaised", "bgHigh", "border", "text", "textDim", "accent", "textOnAccent", "error", "warning"];

/// The login screen has the bar's theme, and lets it write there.
pub fn is_set_up() -> bool {
    Path::new(FOLDER).is_dir()
}

/// (It's the machine's: a test leaves it alone.)
pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    if desk.live { within(desk, order, Path::new(FOLDER)) } else { Ok(false) }
}

fn within(desk: &Desk, order: Option<&Order>, folder: &Path) -> Done {
    let conf = folder.join(CONF);
    if !conf.exists() {
        return Ok(false);
    }
    let Some(order) = order else {
        // (empty: the colours it comes with)
        let changed = write(&conf, "")?;
        keep(folder, "")?;
        return Ok(changed);
    };
    let picture = picture(desk, folder)?;
    let background =
        if picture.is_empty() { String::new() } else { folder.join(&picture).display().to_string() };
    let said = desk.ask(&["localectl", "status"]).unwrap_or_default();
    let layout = said.lines().find_map(|line| line.trim().strip_prefix("X11 Layout:")).map(str::trim);
    let layout = layout.filter(|layout| *layout != "(unset)").unwrap_or_default();
    let mut text = format!("# written by ostrobar whenever its theme changes: {}\n[General]\n", order.theme);
    let mut put = |key: &str, value: &str| text += &format!("{key}={}\n", value.replace(['\n', '\r'], " "));
    for name in COLORS {
        put(name, &order.fill(&format!("{{{{{name}}}}}"))?);
    }
    put("font", &order.fill("{{barFont}}")?);
    put("background", &background);
    put("locale", &order.locale);
    put("layout", layout);
    order.login.iter().for_each(|(key, value)| put(key, value));
    let changed = write(&conf, &text)?;
    keep(folder, &picture)?;
    Ok(changed)
}

/// The wallpaper's copy there: another name for another picture.
fn picture(desk: &Desk, folder: &Path) -> Result<String, String> {
    let Ok(from) = fs::canonicalize(desk.out.join("wallpaper")) else { return Ok(String::new()) };
    let wrong = |e: std::io::Error| format!("{}: {e}", from.display());
    let about = fs::metadata(&from).map_err(wrong)?;
    let mut hasher = DefaultHasher::new();
    (&from, about.len(), about.modified().ok()).hash(&mut hasher);
    let end =
        from.extension().map(|end| format!(".{}", end.to_string_lossy().to_lowercase())).unwrap_or_default();
    let name = format!("{PICTURE}-{:x}{end}", hasher.finish());
    if !folder.join(&name).exists() {
        use std::os::unix::fs::PermissionsExt;
        let new = folder.join(format!("{PICTURE}.new"));
        fs::copy(&from, &new).map_err(wrong)?;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o644)).map_err(wrong)?;
        fs::rename(&new, folder.join(&name)).map_err(wrong)?;
    }
    Ok(name)
}

fn keep(folder: &Path, name: &str) -> Result<(), String> {
    for file in folder.read_dir().into_iter().flatten().flatten() {
        let its = file.file_name().to_string_lossy().into_owned();
        if its.starts_with(PICTURE) && its != name {
            remove(&file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{
        desk::{read, tests::Home},
        order::tests::order,
    };

    #[test]
    fn its_file_and_the_wallpapers_copy() {
        let home = Home::new("sddm");
        let (desk, folder) = (&home.0, home.1.join("sddm"));
        let mut order = order("nord/dark", false, "#ff8000");
        order.login.insert("welcome".into(), "Hello\nthere".into());
        assert_eq!(within(desk, Some(&order), &folder), Ok(false), "not installed");
        write(&folder.join(CONF), "").unwrap();
        assert_eq!(files(desk, Some(&order)), Ok(false), "a test's desktop");
        assert_eq!(
            (within(desk, Some(&order), &folder), within(desk, Some(&order), &folder)),
            (Ok(true), Ok(false))
        );
        let text = read(&folder.join(CONF)).unwrap();
        assert!(text.contains("\naccent=#ff8000\n") && text.contains("\nbackground=\n"), "{text}");
        assert!(text.contains("\nwelcome=Hello there\n"));
        let pictures = || folder.read_dir().unwrap().count() - 1;
        for name in ["a.PNG", "b.jpg"] {
            write(&home.1.join(name), name).unwrap();
            desk.link_anew_to(&desk.out.join("wallpaper"), &home.1.join(name)).unwrap();
            assert_eq!((within(desk, Some(&order), &folder), pictures()), (Ok(true), 1));
        }
        assert_eq!((within(desk, None, &folder), pictures()), (Ok(true), 0));
        assert_eq!(read(&folder.join(CONF)), Ok(String::new()));
    }
}
