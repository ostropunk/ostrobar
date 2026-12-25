//! Chromium and the browsers that are based on it. They are set to use GTK's theme, which is the bar's, and
//! to follow the system for light or dark. These browsers write their settings when they close, so the
//! settings can only be changed while the browser is closed.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, remove_file, write_if_changed},
    theme_request::ThemeRequest,
};
use serde_json::{Map, Value as Json, json};
use std::path::{Path, PathBuf};

pub struct ChromiumBrowser {
    pub name: &'static str,
    /// The browser's folder, inside the config folder.
    pub folder: &'static str,
    pub process: &'static str,
}

pub const CHROMIUM: ChromiumBrowser =
    ChromiumBrowser { name: "chromium", folder: "chromium", process: "chromium" };
pub const CHROME: ChromiumBrowser =
    ChromiumBrowser { name: "chrome", folder: "google-chrome", process: "chrome" };
pub const BRAVE: ChromiumBrowser =
    ChromiumBrowser { name: "brave", folder: "BraveSoftware/Brave-Browser", process: "brave" };
pub const EDGE: ChromiumBrowser =
    ChromiumBrowser { name: "edge", folder: "microsoft-edge", process: "msedge" };

/// The settings to change. The value 1 for the first one means GTK's theme, and 0 for the second one means
/// that the system decides.
const THEME_SETTINGS: [([&str; 3], u8); 2] =
    [(["extensions", "theme", "system_theme"], 1), (["browser", "theme", "color_scheme2"], 0)];

/// The settings that each profile had before. A setting that didn't exist is null.
type EarlierSettings = Map<String, Json>;

pub fn update_files(
    app: &ChromiumBrowser,
    desk: &Desk,
    theme_request: Option<&ThemeRequest>,
) -> ChangeResult {
    let saved_file = desk.output.join(format!("{}-before.json", app.name));
    let browser_profiles = find_profiles(&desk.config.join(app.folder));
    if browser_profiles.is_empty() || theme_request.is_none() && !saved_file.exists() {
        return Ok(false);
    }
    let read_json = |path: &Path| {
        let text = read_or_empty(path)?;
        serde_json::from_str::<Json>(&text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut all_earlier = if saved_file.exists() { read_json(&saved_file)? } else { json!({}) };
    let mut changed_files = Vec::new();
    for (name, path) in browser_profiles {
        let (old_settings, mut new_settings) = (read_json(&path)?, read_json(&path)?);
        let earlier_entry =
            all_earlier.as_object_mut().ok_or("what it was before can't be read")?.entry(name);
        let earlier_settings = earlier_entry
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("what it was before can't be read")?;
        if theme_request.is_some() {
            apply_settings(&mut new_settings, earlier_settings)
        } else {
            restore_settings(&mut new_settings, earlier_settings)
        }
        if new_settings != old_settings {
            changed_files.push((path, new_settings));
        }
    }
    if !changed_files.is_empty() && desk.command_output(&["pgrep", "-x", app.process]).is_some() {
        return Err(
            "it runs: it has the theme once it has been closed, and the bar started or its theme changed"
                .into(),
        );
    }
    // The earlier settings are saved before anything is changed.
    if theme_request.is_some() && !changed_files.is_empty() {
        write_if_changed(&saved_file, &all_earlier.to_string())?;
    }
    for (path, new_settings) in &changed_files {
        write_if_changed(path, &new_settings.to_string())?;
    }
    if theme_request.is_none() {
        remove_file(&saved_file)?;
    }
    Ok(!changed_files.is_empty())
}

/// Returns the name of each profile and the path of its settings file.
fn find_profiles(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = folder.read_dir().into_iter().flatten().flatten();
    let mut found_profiles: Vec<_> = entries
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name == "Default" || name.starts_with("Profile "))
        .map(|name| (name.clone(), folder.join(name).join("Preferences")))
        .filter(|(_, path)| path.is_file())
        .collect();
    found_profiles.sort();
    found_profiles
}

fn apply_settings(settings: &mut Json, earlier_settings: &mut EarlierSettings) {
    for (path, value) in THEME_SETTINGS {
        let pointer = format!("/{}", path.join("/"));
        let old_value = settings.pointer(&pointer).cloned();
        if old_value == Some(value.into()) {
            continue;
        }
        earlier_settings.entry(path.join(".")).or_insert_with(|| old_value.unwrap_or(Json::Null));
        let [first, second, last] = path;
        // A value that isn't an object couldn't be read by the browser here, so it is replaced.
        let mut parent = &mut *settings;
        for key in [first, second] {
            if !parent[key].is_object() {
                parent[key] = json!({});
            }
            parent = &mut parent[key];
        }
        parent[last] = value.into();
    }
}

fn restore_settings(settings: &mut Json, earlier_settings: &EarlierSettings) {
    for (path, _) in THEME_SETTINGS {
        let Some(old_value) = earlier_settings.get(&path.join(".")) else { continue };
        let [first, second, last] = path;
        if !old_value.is_null() {
            settings[first][second][last] = old_value.clone();
            continue;
        }
        // The setting didn't exist before, so it is removed, together with the objects that become empty.
        let Some(outer) = settings.get_mut(first).and_then(Json::as_object_mut) else { continue };
        if let Some(inner) = outer.get_mut(second).and_then(Json::as_object_mut) {
            inner.shift_remove(last);
            if inner.is_empty() {
                outer.shift_remove(second);
            }
        }
        if outer.is_empty()
            && let Some(root) = settings.as_object_mut()
        {
            root.shift_remove(first);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};
    use std::fs;

    #[test]
    fn settings_are_restored_exactly() {
        let home = TestHome::new("chromium");
        let folder = home.desk.config.join("chromium");
        let cases = [
            ("Default", r#"{"browser":{"theme":{"color_scheme2":2}},"z":1,"a":"13394839123456789"}"#),
            ("Profile 1", r#"{"z":{"b":1.5},"extensions":{"settings":{}}}"#),
            ("System Profile", r#"{"z":1}"#),
        ];
        for (name, text) in cases {
            fs::create_dir_all(folder.join(name)).unwrap();
            fs::write(folder.join(name).join("Preferences"), text).unwrap();
        }
        let read_preferences = |name: &str| read_or_empty(&folder.join(name).join("Preferences")).unwrap();
        let theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        assert_eq!(update_files(&CHROMIUM, &home.desk, None), Ok(false));
        assert_eq!(update_files(&CHROMIUM, &home.desk, Some(&theme_request)), Ok(true));
        assert_eq!(update_files(&CHROMIUM, &home.desk, Some(&theme_request)), Ok(false));
        for name in ["Default", "Profile 1"] {
            let settings: Json = serde_json::from_str(&read_preferences(name)).unwrap();
            assert_eq!(settings["extensions"]["theme"]["system_theme"], 1);
            assert_eq!(settings["browser"]["theme"]["color_scheme2"], 0);
        }
        assert_eq!(update_files(&CHROMIUM, &home.desk, None), Ok(true));
        for (name, text) in cases {
            assert_eq!(read_preferences(name), text);
        }
        assert_eq!(update_files(&BRAVE, &home.desk, Some(&theme_request)), Ok(false), "not there");
    }
}
