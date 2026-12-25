//! The login screen (`theming/apps/sddm`, which its install.sh installs with sudo). It gets the theme's
//! colours, the bar's font, corners and texts, and a copy of the wallpaper, because it can't read the user's
//! home folder. It reads them the next time it starts.

use crate::{
    desk::{ChangeResult, Desk, remove_file, write_if_changed},
    theme_request::ThemeRequest,
};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

/// The folder that install.sh makes for the user to write in. The login screen's own folder has a link to the
/// config file in it.
const LOGIN_SCREEN_FOLDER: &str = "/var/lib/ostrobar-sddm";
const CONFIG_FILE: &str = "theme.conf.user";
const PICTURE_PREFIX: &str = "background";
const COLORS: [&str; 10] =
    ["bg", "bgRaised", "bgHigh", "border", "text", "textDim", "accent", "textOnAccent", "error", "warning"];

/// Whether the login screen with the bar's theme is installed, so that its files can be written.
pub fn is_set_up() -> bool {
    Path::new(LOGIN_SCREEN_FOLDER).is_dir()
}

/// The login screen belongs to the whole machine, so a test doesn't change it.
pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    if desk.is_live { update_folder(desk, theme_request, Path::new(LOGIN_SCREEN_FOLDER)) } else { Ok(false) }
}

fn update_folder(desk: &Desk, theme_request: Option<&ThemeRequest>, folder: &Path) -> ChangeResult {
    let config_file = folder.join(CONFIG_FILE);
    if !config_file.exists() {
        return Ok(false);
    }
    let Some(theme_request) = theme_request else {
        // With an empty file, the login screen uses the colours that it comes with.
        let has_changed = write_if_changed(&config_file, "")?;
        remove_other_pictures(folder, "")?;
        return Ok(has_changed);
    };
    let picture_name = copy_wallpaper(desk, folder)?;
    let picture_path = if picture_name.is_empty() {
        String::new()
    } else {
        folder.join(&picture_name).display().to_string()
    };
    let output = desk.command_output(&["localectl", "status"]).unwrap_or_default();
    let layout = output.lines().find_map(|line| line.trim().strip_prefix("X11 Layout:")).map(str::trim);
    let layout = layout.filter(|layout| *layout != "(unset)").unwrap_or_default();
    let mut text =
        format!("# written by ostrobar whenever its theme changes: {}\n[General]\n", theme_request.theme);
    let mut add_setting =
        |key: &str, value: &str| text += &format!("{key}={}\n", value.replace(['\n', '\r'], " "));
    for name in COLORS {
        add_setting(name, &theme_request.fill_template(&format!("{{{{{name}}}}}"))?);
    }
    add_setting("font", &theme_request.fill_template("{{barFont}}")?);
    add_setting("background", &picture_path);
    add_setting("locale", &theme_request.locale);
    add_setting("layout", layout);
    theme_request.login.iter().for_each(|(key, value)| add_setting(key, value));
    let has_changed = write_if_changed(&config_file, &text)?;
    remove_other_pictures(folder, &picture_name)?;
    Ok(has_changed)
}

/// Copies the wallpaper to the folder, and returns the name of the copy. Another picture gets another name.
fn copy_wallpaper(desk: &Desk, folder: &Path) -> Result<String, String> {
    let Ok(source) = fs::canonicalize(desk.output.join("wallpaper")) else { return Ok(String::new()) };
    let to_message = |e: std::io::Error| format!("{}: {e}", source.display());
    let metadata = fs::metadata(&source).map_err(to_message)?;
    let mut hasher = DefaultHasher::new();
    (&source, metadata.len(), metadata.modified().ok()).hash(&mut hasher);
    let extension = source
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let name = format!("{PICTURE_PREFIX}-{:x}{extension}", hasher.finish());
    if !folder.join(&name).exists() {
        use std::os::unix::fs::PermissionsExt;
        let new_file = folder.join(format!("{PICTURE_PREFIX}.new"));
        fs::copy(&source, &new_file).map_err(to_message)?;
        fs::set_permissions(&new_file, fs::Permissions::from_mode(0o644)).map_err(to_message)?;
        fs::rename(&new_file, folder.join(&name)).map_err(to_message)?;
    }
    Ok(name)
}

fn remove_other_pictures(folder: &Path, kept_name: &str) -> Result<(), String> {
    for file in folder.read_dir().into_iter().flatten().flatten() {
        let file_name = file.file_name().to_string_lossy().into_owned();
        if file_name.starts_with(PICTURE_PREFIX) && file_name != kept_name {
            remove_file(&file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{
        desk::{read_or_empty, tests::TestHome},
        theme_request::tests::sample_theme_request,
    };

    #[test]
    fn the_config_and_the_wallpaper_are_written() {
        let home = TestHome::new("sddm");
        let (desk, folder) = (&home.desk, home.folder.join("sddm"));
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.login.insert("welcome".into(), "Hello\nthere".into());
        assert_eq!(update_folder(desk, Some(&theme_request), &folder), Ok(false), "not installed");
        write_if_changed(&folder.join(CONFIG_FILE), "").unwrap();
        assert_eq!(update_files(desk, Some(&theme_request)), Ok(false), "a test's desktop");
        assert_eq!(
            (
                update_folder(desk, Some(&theme_request), &folder),
                update_folder(desk, Some(&theme_request), &folder)
            ),
            (Ok(true), Ok(false))
        );
        let text = read_or_empty(&folder.join(CONFIG_FILE)).unwrap();
        assert!(text.contains("\naccent=#ff8000\n") && text.contains("\nbackground=\n"), "{text}");
        assert!(text.contains("\nwelcome=Hello there\n"));
        let picture_count = || folder.read_dir().unwrap().count() - 1;
        for name in ["a.PNG", "b.jpg"] {
            write_if_changed(&home.folder.join(name), name).unwrap();
            desk.replace_link_to(&desk.output.join("wallpaper"), &home.folder.join(name)).unwrap();
            assert_eq!((update_folder(desk, Some(&theme_request), &folder), picture_count()), (Ok(true), 1));
        }
        assert_eq!((update_folder(desk, None, &folder), picture_count()), (Ok(true), 0));
        assert_eq!(read_or_empty(&folder.join(CONFIG_FILE)), Ok(String::new()));
    }
}
