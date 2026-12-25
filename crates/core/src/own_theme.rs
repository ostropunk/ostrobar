//! A theme that the user is making. It is previewed on the bar before it has a file, and is then saved as one
//! of the user's themes.

use crate::{Object, folders::Folders, theme::Rgb};
use ostrobar_protocol::look::COLORS;
use serde_json::{Value as Json, json};
use std::path::PathBuf;

/// The reasons why a theme can't be saved, as they are sent to the pill that asked: it has no usable name, or
/// the name belongs to one of the bar's own themes.
pub const REASON_NO_NAME: &str = "name";
pub const REASON_BUILT_IN: &str = "builtin";
/// The most characters in a theme's name, and in the name of its folder.
const MAX_NAME_AND_FOLDER_CHARACTERS: (usize, usize) = (60, 40);

/// Reads `{ "light": false, "colors": { "bg": "#2d353b", … } }`, which is shown on top of the current theme.
/// Returns an error if a colour isn't one that themes have.
pub fn read_preview(data: &Json) -> Result<Object, String> {
    let mut colors = Object::new();
    for (name, color) in data.get("colors").and_then(Json::as_object).ok_or("which \"colors\"?")? {
        let color = color.as_str().and_then(Rgb::parse).filter(|_| is_color(name));
        colors.insert(
            name.clone(),
            color.ok_or_else(|| format!("\"{name}\" isn't a theme's colour"))?.to_hex().into(),
        );
    }
    let mut preview = Object::from_iter([("colors".to_owned(), Json::Object(colors))]);
    if let Some(is_light) = data.get("light").and_then(Json::as_bool) {
        preview.insert("light".into(), is_light.into());
    }
    Ok(preview)
}

/// Turns the same data, together with a `name` and how the theme was `made`, into one of the user's themes.
/// Returns the theme's name in the config, the path of its file and the text of the file. The file replaces
/// any earlier theme with the same name and lightness.
pub fn build_theme_file(folders: &Folders, data: &Json) -> Result<(String, PathBuf, String), String> {
    let name = data.get("name").and_then(Json::as_str).unwrap_or_default().trim();
    let name: String =
        name.chars().filter(|c| !c.is_control()).take(MAX_NAME_AND_FOLDER_CHARACTERS.0).collect();
    let scheme = scheme_name(&name);
    if scheme.is_empty() {
        return Err(REASON_NO_NAME.into());
    }
    let [user_path, _] = folders.theme_files(&scheme);
    if folders.has_shipped_scheme(&scheme) {
        return Err(REASON_BUILT_IN.into());
    }
    let preview = read_preview(data)?;
    let color_value = |name: &str| preview["colors"].get(name).and_then(Json::as_str);
    if let Some(missing) = COLORS.into_iter().find(|name| is_color(name) && color_value(name).is_none()) {
        return Err(format!("no \"{missing}\""));
    }
    let is_light = preview.get("light") == Some(&Json::Bool(true));
    let (variant, title, order) = if is_light { ("light", "Light", 2) } else { ("dark", "Dark", 1) };
    let color_lines =
        COLORS.into_iter().filter_map(|name| Some(format!("        \"{name}\": \"{}\"", color_value(name)?)));
    let color_lines = color_lines.collect::<Vec<_>>().join(",\n");
    let recipe = data.get("recipe").filter(|recipe| recipe.is_object());
    let recipe_line = recipe.map(|recipe| format!("    \"recipe\": {recipe},\n")).unwrap_or_default();
    let text = format!(
        "// Made in ⚙. Edit it as you like: docs/reference/theme-files.md.\n{{\n    \"name\": {}, \"variant\": \"{title}\", \
         \"order\": {order},\n    \"light\": {is_light},\n    \"inherits\": \"base\",\n{recipe_line}    \"colors\": {{\n{color_lines}\n    }}\n}}\n",
        json!(name)
    );
    Ok((format!("{scheme}/{variant}"), user_path.with_extension("").join(format!("{variant}.json")), text))
}

fn is_color(name: &str) -> bool {
    name != "clear" && COLORS.contains(&name)
}

/// Returns the name of the theme's folder. "Moss & Stone" is in "moss-stone".
fn scheme_name(name: &str) -> String {
    let words: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .take(MAX_NAME_AND_FOLDER_CHARACTERS.1)
        .collect();
    words.split_whitespace().collect::<Vec<_>>().join("-")
}
