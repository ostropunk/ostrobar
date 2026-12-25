//! The settings for what the theme changes outside the bar: the wallpaper and the cursor. For both, the
//! user's own choice is used instead of the theme's.

use crate::{
    BarState,
    elements::{button, capitalize, column, drop_down, field, help_text, line, toggle},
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
const BAR_CURSOR_PREFIX: &str = "ostrobar-cursor";
const SCREEN_RATIO: f32 = 16.0 / 9.0;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wallpaper {
    /// The path of the picture that is shown.
    picture_path: String,
    /// Whether that picture is the theme's own.
    is_from_theme: bool,
    credit: String,
    licence: String,
    /// The key in "pictures" of the user's picture that the current theme uses, such as "default" or "dark".
    /// Empty if the user has none for it.
    picture_key: String,
    /// The path of the picture that an automation has set. Empty if none has.
    from_automation: String,
}

impl BarState {
    /// Whether an app follows the bar's theme. An app that the config doesn't name does.
    pub fn is_app_themed(&self, app: &str) -> bool {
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
        pictures.get(&self.wallpaper.picture_key).and_then(Json::as_str).unwrap_or_default().into()
    }

    /// Returns `"pictures"` with another picture for the current theme. An empty path removes the user's
    /// picture.
    pub fn pictures_with_own(&self, path: &str) -> Json {
        self.pictures_with_entry(
            if self.wallpaper.picture_key.is_empty() {
                &self.theme.name
            } else {
                &self.wallpaper.picture_key
            },
            path,
        )
    }

    /// Returns the user's picture for a certain theme, if that theme has one of its own.
    pub fn picture_for_theme(&self, theme: &str) -> Option<String> {
        self.pictures().get(theme).and_then(Json::as_str).filter(|path| !path.is_empty()).map(Into::into)
    }

    pub fn pictures_with_entry(&self, key: &str, path: &str) -> Json {
        let mut pictures = self.pictures();
        match path.trim() {
            "" => _ = pictures.shift_remove(key),
            path => _ = pictures.insert(key.into(), json!(path)),
        }
        if pictures.is_empty() { Json::Null } else { Json::Object(pictures) }
    }
}

pub fn wallpaper_section(bar_state: &BarState, texts: &Texts) -> Vec<Node> {
    let name = texts.t("wallpaper", &[]);
    let mut nodes =
        vec![toggle(name.clone(), bar_state.is_app_themed("wallpaper"), "set:themeApps.wallpaper")];
    if !bar_state.is_app_themed("wallpaper") {
        return nodes;
    }
    let own_path = bar_state.own_picture();
    let picture = Kind::Picture { path: bar_state.wallpaper.picture_path.clone(), ratio: Some(SCREEN_RATIO) };
    let picture_node =
        Node::from(picture).spoken("").id(format!("shown {}", bar_state.wallpaper.picture_path));
    let hint = texts.t("a_picture_or_a_folder_of", &[]);
    let mut details = vec![
        help_text(picture_source(bar_state, texts, &own_path)),
        field(String::new(), hint, own_path.clone(), "picture").spoken(&*name),
    ];
    if !own_path.is_empty() {
        details.push(restore_button(&name, "restore:picture", texts));
    }
    // The picture takes a third of the width.
    let grid = Kind::Grid { columns: 3, gap: 2.0, children: vec![picture_node, column(1.0, details).grow()] };
    nodes.push(grid.into());
    nodes
}

/// Describes where the picture that is shown comes from.
fn picture_source(bar_state: &BarState, texts: &Texts, own_path: &str) -> String {
    let wallpaper = &bar_state.wallpaper;
    let scheme = bar_state.theme.name.split('/').next().unwrap_or_default();
    if !wallpaper.from_automation.is_empty() {
        return texts.t("wall_from_automation", &[("path", wallpaper.from_automation.as_str().into())]);
    }
    if !own_path.is_empty() {
        let title =
            bar_state.themes.iter().find(|theme| theme.scheme == scheme).map_or(scheme, |theme| &theme.title);
        let text_key = match wallpaper.picture_key.as_str() {
            "default" => "wall_yours_every",
            "light" => "wall_yours_light",
            "dark" => "wall_yours_dark",
            key if key == scheme => "wall_yours_scheme",
            _ => "wall_yours_theme",
        };
        return texts.t(text_key, &[("path", own_path.into()), ("scheme", title.into())]);
    }
    if wallpaper.is_from_theme {
        let text_values =
            [("credit", wallpaper.credit.as_str().into()), ("licence", wallpaper.licence.as_str().into())];
        return texts.t("wall_the_theme_s", &text_values);
    }
    texts.t("wall_gradient", &[])
}

pub fn cursor_section(bar_state: &BarState, texts: &Texts, installed_themes: &[String]) -> Vec<Node> {
    let name = texts.t("cursor", &[]);
    let mut nodes = vec![toggle(name.clone(), bar_state.is_app_themed("cursor"), "set:themeApps.cursor")];
    if !bar_state.is_app_themed("cursor") {
        return nodes;
    }
    let own_theme = bar_state.text_setting("cursorTheme");
    let mut options = vec![(String::new(), texts.t("cursor_the_theme_s", &[]))];
    options.extend(installed_themes.iter().map(|theme_name| (theme_name.clone(), theme_name.clone())));
    if !own_theme.is_empty() && !installed_themes.contains(&own_theme) {
        options.push((
            own_theme.clone(),
            texts.t("cursor_not_installed", &[("name", own_theme.as_str().into())]),
        ));
    }
    nodes.push(drop_down(name.clone(), options, &own_theme, "set:cursorTheme"));
    let (color, outline) = (bar_state.text_setting("cursorColor"), bar_state.text_setting("cursorOutline"));
    let has_own_colors = !color.is_empty() || !outline.is_empty();
    if own_theme.is_empty() && has_own_colors {
        let or_default = |color: &str, default_color: &str| {
            if color.is_empty() { default_color } else { color }.to_owned()
        };
        let text_values = [
            ("color", or_default(&color, "accent").into()),
            ("outline", or_default(&outline, "text").into()),
        ];
        nodes.push(help_text(texts.t("cursor_your_colours", &text_values)));
    }
    if !own_theme.is_empty() || has_own_colors {
        nodes.push(restore_button(&name, "restore:cursor", texts));
    }
    nodes
}

pub fn contrast_choice(bar_state: &BarState, texts: &Texts) -> Node {
    let options = [("", "the_theme_s"), ("readable", "readable_wcag_aa")];
    let options = options.map(|(value, key)| (value.to_owned(), capitalize(&texts.t(key, &[])))).to_vec();
    let current_value = bar_state.text_setting("contrast");
    drop_down(
        texts.t("contrast", &[]),
        options,
        if current_value == "readable" { &current_value } else { "" },
        "set:contrast",
    )
}

fn restore_button(name: &str, action: &str, texts: &Texts) -> Node {
    let label = texts.t("restore_default", &[]);
    let spoken = format!("{name}: {label}");
    line(0.0, vec![button(label, "", action).spoken(spoken).id(action)])
}

/// Returns the installed cursor themes that the user can choose, without the bar's own.
pub fn installed_cursor_themes() -> Vec<String> {
    let folder_from =
        |variable: &str| env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
    let home = folder_from("HOME").unwrap_or_default();
    let data_folder = folder_from("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let shared_folders = env::var("XDG_DATA_DIRS").ok().filter(|dirs| !dirs.is_empty());
    let shared_folders = shared_folders.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut icon_folders = vec![data_folder.join("icons"), home.join(".icons")];
    icon_folders.extend(shared_folders.split(':').map(|dir| Path::new(dir).join("icons")));
    cursor_themes_in(&icon_folders)
}

fn cursor_themes_in(folders: &[PathBuf]) -> Vec<String> {
    let is_cursor_theme =
        |folder: &Path| folder.join("cursors").is_dir() || folder.join("manifest.hl").is_file();
    let entries = folders.iter().filter_map(|folder| folder.read_dir().ok()).flatten().flatten();
    let names = entries
        .filter(|entry| is_cursor_theme(&entry.path()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned());
    let mut theme_names: Vec<_> = names.filter(|name| !name.starts_with(BAR_CURSOR_PREFIX)).collect();
    theme_names.sort_by_key(|name| name.to_lowercase());
    theme_names.dedup();
    theme_names
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_users_own_picture_is_replaced() {
        let new_bar_state = |pictures: Json, key: &str| -> BarState {
            serde_json::from_value(json!({
                "settings": { "wallpaper": { "pictures": pictures } },
                "theme": { "name": "nord/dark", "light": false },
                "wallpaper": { "pictureKey": key },
            }))
            .unwrap()
        };
        assert_eq!(
            new_bar_state(json!({}), "").pictures_with_own(" ~/a.png "),
            json!({ "nord/dark": "~/a.png" })
        );
        // The picture that is in use is replaced, and no second one is added beside it.
        let bar_state = new_bar_state(json!({ "nord": "~/n.png", "default": "~/d.png" }), "nord");
        assert_eq!(
            bar_state.pictures_with_own("~/a.png"),
            json!({ "nord": "~/a.png", "default": "~/d.png" })
        );
        assert_eq!(bar_state.pictures_with_own(""), json!({ "default": "~/d.png" }));
        assert_eq!(new_bar_state(json!({ "nord": "~/n.png" }), "nord").pictures_with_own(""), Json::Null);
    }

    #[test]
    fn only_themes_with_cursors_are_found() {
        let icons = env::temp_dir().join(format!("ostrobar-cursors-{}", std::process::id()));
        for folder in ["Zed/cursors", "adwaita/cursors", "Papirus/apps", "ostrobar-cursor-1/cursors"] {
            std::fs::create_dir_all(icons.join(folder)).unwrap();
        }
        let theme_names = cursor_themes_in(&[icons.clone(), icons.join("none"), icons.clone()]);
        std::fs::remove_dir_all(&icons).unwrap();
        assert_eq!(theme_names, ["adwaita", "Zed"]);
    }
}
