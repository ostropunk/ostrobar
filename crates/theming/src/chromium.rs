//! Chromium and the browsers that are based on it. They are set to use GTK's theme, which is the bar's, and
//! to follow the system for light or dark. These browsers write their settings when they close, so the
//! settings can only be changed while the browser is closed.

use crate::{
    desk::{Desk, Done, read, remove, write},
    order::Order,
};
use serde_json::{Map, Value as Json, json};
use std::path::{Path, PathBuf};

pub struct App {
    pub name: &'static str,
    /// The browser's folder, inside the config folder.
    pub folder: &'static str,
    pub process: &'static str,
}

pub const CHROMIUM: App = App { name: "chromium", folder: "chromium", process: "chromium" };
pub const CHROME: App = App { name: "chrome", folder: "google-chrome", process: "chrome" };
pub const BRAVE: App = App { name: "brave", folder: "BraveSoftware/Brave-Browser", process: "brave" };
pub const EDGE: App = App { name: "edge", folder: "microsoft-edge", process: "msedge" };

/// The settings to change. The value 1 for the first one means GTK's theme, and 0 for the second one means
/// that the system decides.
const WANTED: [([&str; 3], u8); 2] =
    [(["extensions", "theme", "system_theme"], 1), (["browser", "theme", "color_scheme2"], 0)];

/// The settings that each profile had before. A setting that didn't exist is null.
type Before = Map<String, Json>;

pub fn files(app: &App, desk: &Desk, order: Option<&Order>) -> Done {
    let kept = desk.out.join(format!("{}-before.json", app.name));
    let profiles = profiles(&desk.config.join(app.folder));
    if profiles.is_empty() || order.is_none() && !kept.exists() {
        return Ok(false);
    }
    let parsed = |path: &Path| {
        let text = read(path)?;
        serde_json::from_str::<Json>(&text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut before = if kept.exists() { parsed(&kept)? } else { json!({}) };
    let mut changed = Vec::new();
    for (name, path) in profiles {
        let (was, mut now) = (parsed(&path)?, parsed(&path)?);
        let its = before.as_object_mut().ok_or("what it was before can't be read")?.entry(name);
        let its =
            its.or_insert_with(|| json!({})).as_object_mut().ok_or("what it was before can't be read")?;
        if order.is_some() {
            take(&mut now, its)
        } else {
            put_back(&mut now, its)
        }
        if now != was {
            changed.push((path, now));
        }
    }
    if !changed.is_empty() && desk.ask(&["pgrep", "-x", app.process]).is_some() {
        return Err(
            "it runs: it has the theme once it has been closed, and the bar started or its theme changed"
                .into(),
        );
    }
    // The earlier settings are saved before anything is changed.
    if order.is_some() && !changed.is_empty() {
        write(&kept, &before.to_string())?;
    }
    for (path, now) in &changed {
        write(path, &now.to_string())?;
    }
    if order.is_none() {
        remove(&kept)?;
    }
    Ok(!changed.is_empty())
}

/// Returns the name of each profile and the path of its settings file.
fn profiles(folder: &Path) -> Vec<(String, PathBuf)> {
    let all = folder.read_dir().into_iter().flatten().flatten();
    let mut all: Vec<_> = all
        .filter_map(|one| one.file_name().into_string().ok())
        .filter(|name| name == "Default" || name.starts_with("Profile "))
        .map(|name| (name.clone(), folder.join(name).join("Preferences")))
        .filter(|(_, path)| path.is_file())
        .collect();
    all.sort();
    all
}

fn take(now: &mut Json, before: &mut Before) {
    for (path, value) in WANTED {
        let pointer = format!("/{}", path.join("/"));
        let had = now.pointer(&pointer).cloned();
        if had == Some(value.into()) {
            continue;
        }
        before.entry(path.join(".")).or_insert_with(|| had.unwrap_or(Json::Null));
        let [first, second, last] = path;
        // A value that isn't an object couldn't be read by the browser here, so it is replaced.
        let mut at = &mut *now;
        for key in [first, second] {
            if !at[key].is_object() {
                at[key] = json!({});
            }
            at = &mut at[key];
        }
        at[last] = value.into();
    }
}

fn put_back(now: &mut Json, before: &Before) {
    for (path, _) in WANTED {
        let Some(had) = before.get(&path.join(".")) else { continue };
        let [first, second, last] = path;
        if !had.is_null() {
            now[first][second][last] = had.clone();
            continue;
        }
        // The setting didn't exist before, so it is removed, together with the objects that become empty.
        let Some(outer) = now.get_mut(first).and_then(Json::as_object_mut) else { continue };
        if let Some(inner) = outer.get_mut(second).and_then(Json::as_object_mut) {
            inner.shift_remove(last);
            if inner.is_empty() {
                outer.shift_remove(second);
            }
        }
        if outer.is_empty()
            && let Some(all) = now.as_object_mut()
        {
            all.shift_remove(first);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};
    use std::fs;

    #[test]
    fn taken_and_put_back_exactly() {
        let home = Home::new("chromium");
        let folder = home.0.config.join("chromium");
        let all = [
            ("Default", r#"{"browser":{"theme":{"color_scheme2":2}},"z":1,"a":"13394839123456789"}"#),
            ("Profile 1", r#"{"z":{"b":1.5},"extensions":{"settings":{}}}"#),
            ("System Profile", r#"{"z":1}"#),
        ];
        for (name, text) in all {
            fs::create_dir_all(folder.join(name)).unwrap();
            fs::write(folder.join(name).join("Preferences"), text).unwrap();
        }
        let now = |name: &str| read(&folder.join(name).join("Preferences")).unwrap();
        let order = order("nord/dark", false, "#ff8000");
        assert_eq!(files(&CHROMIUM, &home.0, None), Ok(false));
        assert_eq!(files(&CHROMIUM, &home.0, Some(&order)), Ok(true));
        assert_eq!(files(&CHROMIUM, &home.0, Some(&order)), Ok(false));
        for name in ["Default", "Profile 1"] {
            let now: Json = serde_json::from_str(&now(name)).unwrap();
            assert_eq!(now["extensions"]["theme"]["system_theme"], 1);
            assert_eq!(now["browser"]["theme"]["color_scheme2"], 0);
        }
        assert_eq!(files(&CHROMIUM, &home.0, None), Ok(true));
        for (name, text) in all {
            assert_eq!(now(name), text);
        }
        assert_eq!(files(&BRAVE, &home.0, Some(&order)), Ok(false), "not there");
    }
}
