//! The settings for what the theme changes outside the bar: the wallpaper and the pointer. For both, the
//! user's own choice is used instead of the theme's.

use crate::{
    Got,
    parts::{button, capitalize, choice, column, faint, field, line, toggle},
};
use ostrobar_pill::Texts;
use ostrobar_protocol::node::{Kind, Node};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::{
    env,
    path::{Path, PathBuf},
};

/// The names of the bar's own cursor themes begin with this.
const OURS: &str = "ostrobar-cursor";
const SCREEN: f32 = 16.0 / 9.0;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Wallpaper {
    /// The path of the picture that is shown.
    shown: String,
    /// Whether that picture is the theme's own.
    themes: bool,
    credit: String,
    licence: String,
    /// The key in "pictures" of the user's picture that the current theme uses, such as "default" or "dark".
    /// Empty if the user has none for it.
    key: String,
    /// The path of the picture that an automation has set. Empty if none has.
    now: String,
}

impl Got {
    /// Whether an app follows the bar's theme. An app that the config doesn't name does.
    pub fn follows(&self, app: &str) -> bool {
        let apps = self.settings.get("themeApps");
        apps.and_then(|apps| apps.get(app)) != Some(&Json::Bool(false))
    }

    fn pictures(&self) -> serde_json::Map<String, Json> {
        let pictures = self.settings.get("wallpaper").and_then(|wallpaper| wallpaper.get("pictures"));
        pictures.and_then(Json::as_object).cloned().unwrap_or_default()
    }

    /// Returns the user's own picture for the current theme.
    fn own_picture(&self) -> String {
        let pictures = self.pictures();
        pictures.get(&self.wallpaper.key).and_then(Json::as_str).unwrap_or_default().into()
    }

    /// Returns `"pictures"` with another picture for the current theme. An empty path removes the user's
    /// picture.
    pub fn pictures_with(&self, path: &str) -> Json {
        self.pictures_at(
            if self.wallpaper.key.is_empty() { &self.theme.name } else { &self.wallpaper.key },
            path,
        )
    }

    /// Returns the user's picture for a certain theme, if that theme has one of its own.
    pub fn picture_of(&self, theme: &str) -> Option<String> {
        self.pictures().get(theme).and_then(Json::as_str).filter(|path| !path.is_empty()).map(Into::into)
    }

    pub fn pictures_at(&self, key: &str, path: &str) -> Json {
        let mut pictures = self.pictures();
        match path.trim() {
            "" => _ = pictures.shift_remove(key),
            path => _ = pictures.insert(key.into(), json!(path)),
        }
        if pictures.is_empty() { Json::Null } else { Json::Object(pictures) }
    }
}

pub fn wallpaper(got: &Got, words: &Texts) -> Vec<Node> {
    let name = words.t("wallpaper", &[]);
    let mut all = vec![toggle(name.clone(), got.follows("wallpaper"), "set:themeApps.wallpaper")];
    if !got.follows("wallpaper") {
        return all;
    }
    let own = got.own_picture();
    let shown = Kind::Picture { path: got.wallpaper.shown.clone(), ratio: Some(SCREEN) };
    let shown = Node::from(shown).spoken("").id(format!("shown {}", got.wallpaper.shown));
    let hint = words.t("a_picture_or_a_folder_of", &[]);
    let mut about = vec![
        faint(whose(got, words, &own)),
        field(String::new(), hint, own.clone(), "picture").spoken(&*name),
    ];
    if !own.is_empty() {
        about.push(restore(&name, "restore:picture", words));
    }
    // The picture takes a third of the width.
    let both = Kind::Grid { columns: 3, gap: 2.0, children: vec![shown, column(1.0, about).grow()] };
    all.push(both.into());
    all
}

/// Describes where the picture that is shown comes from.
fn whose(got: &Got, words: &Texts, own: &str) -> String {
    let at = &got.wallpaper;
    let scheme = got.theme.name.split('/').next().unwrap_or_default();
    if !at.now.is_empty() {
        return words.t("wall_from_automation", &[("path", at.now.as_str().into())]);
    }
    if !own.is_empty() {
        let title = got.themes.iter().find(|theme| theme.scheme == scheme).map_or(scheme, |t| &t.title);
        let says = match at.key.as_str() {
            "default" => "wall_yours_every",
            "light" => "wall_yours_light",
            "dark" => "wall_yours_dark",
            key if key == scheme => "wall_yours_scheme",
            _ => "wall_yours_theme",
        };
        return words.t(says, &[("path", own.into()), ("scheme", title.into())]);
    }
    if at.themes {
        let about = [("credit", at.credit.as_str().into()), ("licence", at.licence.as_str().into())];
        return words.t("wall_the_theme_s", &about);
    }
    words.t("wall_gradient", &[])
}

pub fn pointer(got: &Got, words: &Texts, installed: &[String]) -> Vec<Node> {
    let name = words.t("pointer", &[]);
    let mut all = vec![toggle(name.clone(), got.follows("cursor"), "set:themeApps.cursor")];
    if !got.follows("cursor") {
        return all;
    }
    let own = got.setting("cursorTheme");
    let mut options = vec![(String::new(), words.t("pointer_the_theme_s", &[]))];
    options.extend(installed.iter().map(|one| (one.clone(), one.clone())));
    if !own.is_empty() && !installed.contains(&own) {
        options.push((own.clone(), words.t("pointer_not_installed", &[("name", own.as_str().into())])));
    }
    all.push(choice(name.clone(), options, &own, "set:cursorTheme"));
    let (color, outline) = (got.setting("cursorColor"), got.setting("cursorOutline"));
    let colored = !color.is_empty() || !outline.is_empty();
    if own.is_empty() && colored {
        let or = |one: &str, otherwise: &str| if one.is_empty() { otherwise } else { one }.to_owned();
        let both = [("color", or(&color, "accent").into()), ("outline", or(&outline, "text").into())];
        all.push(faint(words.t("pointer_your_colours", &both)));
    }
    if !own.is_empty() || colored {
        all.push(restore(&name, "restore:pointer", words));
    }
    all
}

pub fn contrast(got: &Got, words: &Texts) -> Node {
    let options = [("", "the_theme_s"), ("readable", "readable_wcag_aa")];
    let options = options.map(|(value, key)| (value.to_owned(), capitalize(&words.t(key, &[])))).to_vec();
    let now = got.setting("contrast");
    choice(words.t("contrast", &[]), options, if now == "readable" { &now } else { "" }, "set:contrast")
}

fn restore(name: &str, action: &str, words: &Texts) -> Node {
    let label = words.t("restore_default", &[]);
    let spoken = format!("{name}: {label}");
    line(0.0, vec![button(label, "", action).spoken(spoken).id(action)])
}

/// Returns the installed cursor themes that the user can choose, without the bar's own.
pub fn cursor_themes() -> Vec<String> {
    let folder = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let home = folder("HOME").unwrap_or_default();
    let data = folder("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let shared = env::var("XDG_DATA_DIRS").ok().filter(|dirs| !dirs.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut all = vec![data.join("icons"), home.join(".icons")];
    all.extend(shared.split(':').map(|dir| Path::new(dir).join("icons")));
    themes_in(&all)
}

fn themes_in(folders: &[PathBuf]) -> Vec<String> {
    let is = |theme: &Path| theme.join("cursors").is_dir() || theme.join("manifest.hl").is_file();
    let found = folders.iter().filter_map(|folder| folder.read_dir().ok()).flatten().flatten();
    let found = found.filter(|one| is(&one.path())).map(|one| one.file_name().to_string_lossy().into_owned());
    let mut all: Vec<_> = found.filter(|name| !name.starts_with(OURS)).collect();
    all.sort_by_key(|name| name.to_lowercase());
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_picture_of_ones_own() {
        let got = |pictures: Json, key: &str| -> Got {
            serde_json::from_value(json!({
                "settings": { "wallpaper": { "pictures": pictures } },
                "theme": { "name": "nord/dark", "light": false },
                "wallpaper": { "key": key },
            }))
            .unwrap()
        };
        assert_eq!(got(json!({}), "").pictures_with(" ~/a.png "), json!({ "nord/dark": "~/a.png" }));
        // The picture that is in use is replaced, and no second one is added beside it.
        let both = got(json!({ "nord": "~/n.png", "default": "~/d.png" }), "nord");
        assert_eq!(both.pictures_with("~/a.png"), json!({ "nord": "~/a.png", "default": "~/d.png" }));
        assert_eq!(both.pictures_with(""), json!({ "default": "~/d.png" }));
        assert_eq!(got(json!({ "nord": "~/n.png" }), "nord").pictures_with(""), Json::Null);
    }

    #[test]
    fn themes_with_a_cursor() {
        let icons = env::temp_dir().join(format!("ostrobar-cursors-{}", std::process::id()));
        for folder in ["Zed/cursors", "adwaita/cursors", "Papirus/apps", "ostrobar-cursor-1/cursors"] {
            std::fs::create_dir_all(icons.join(folder)).unwrap();
        }
        let found = themes_in(&[icons.clone(), icons.join("none"), icons.clone()]);
        std::fs::remove_dir_all(&icons).unwrap();
        assert_eq!(found, ["adwaita", "Zed"]);
    }
}
