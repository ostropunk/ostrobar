//! A theme that's being made: worn before there's a file, and then written as one of the user's.

use crate::{Object, folders::Folders, theme::Rgb};
use ostrobar_protocol::look::COLORS;
use serde_json::{Value as Json, json};
use std::path::PathBuf;

/// Why it can't be kept, as who asked is told.
pub const NO_NAME: &str = "name";
pub const THE_BARS: &str = "builtin";
/// A name's, and its folder's.
const LONGEST: (usize, usize) = (60, 40);

/// `{ "light": false, "colors": { "bg": "#2d353b", … } }` over the theme that's on: only colours a theme has.
pub fn preview(data: &Json) -> Result<Object, String> {
    let mut colors = Object::new();
    for (name, color) in data.get("colors").and_then(Json::as_object).ok_or("which \"colors\"?")? {
        let color = color.as_str().and_then(Rgb::parse).filter(|_| is_color(name));
        colors.insert(
            name.clone(),
            color.ok_or_else(|| format!("\"{name}\" isn't a theme's colour"))?.hex().into(),
        );
    }
    let mut worn = Object::from_iter([("colors".to_owned(), Json::Object(colors))]);
    if let Some(light) = data.get("light").and_then(Json::as_bool) {
        worn.insert("light".into(), light.into());
    }
    Ok(worn)
}

/// The same with a `name` and how it was `made`, as a theme of the user's: what it's called in the config, its file and the
/// file's text. One of that name and lightness is replaced.
pub fn file(folders: &Folders, data: &Json) -> Result<(String, PathBuf, String), String> {
    let name = data.get("name").and_then(Json::as_str).unwrap_or_default().trim();
    let name: String = name.chars().filter(|c| !c.is_control()).take(LONGEST.0).collect();
    let scheme = scheme(&name);
    if scheme.is_empty() {
        return Err(NO_NAME.into());
    }
    let [yours, _] = folders.theme(&scheme);
    if folders.ships_scheme(&scheme) {
        return Err(THE_BARS.into());
    }
    let worn = preview(data)?;
    let its = |name: &str| worn["colors"].get(name).and_then(Json::as_str);
    if let Some(missing) = COLORS.into_iter().find(|name| is_color(name) && its(name).is_none()) {
        return Err(format!("no \"{missing}\""));
    }
    let light = worn.get("light") == Some(&Json::Bool(true));
    let (variant, title, order) = if light { ("light", "Light", 2) } else { ("dark", "Dark", 1) };
    let all = COLORS.into_iter().filter_map(|name| Some(format!("        \"{name}\": \"{}\"", its(name)?)));
    let all = all.collect::<Vec<_>>().join(",\n");
    let made = data.get("made").filter(|made| made.is_object());
    let made = made.map(|made| format!("    \"made\": {made},\n")).unwrap_or_default();
    let text = format!(
        "// Made in ⚙. Edit it as you like: docs/reference/theme-files.md.\n{{\n    \"name\": {}, \"variant\": \"{title}\", \
         \"order\": {order},\n    \"light\": {light},\n    \"inherits\": \"base\",\n{made}    \"colors\": {{\n{all}\n    }}\n}}\n",
        json!(name)
    );
    Ok((format!("{scheme}/{variant}"), yours.with_extension("").join(format!("{variant}.json")), text))
}

fn is_color(name: &str) -> bool {
    name != "clear" && COLORS.contains(&name)
}

/// Its folder's name: "Moss & Stone" is in "moss-stone".
fn scheme(name: &str) -> String {
    let lower: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .take(LONGEST.1)
        .collect();
    lower.split_whitespace().collect::<Vec<_>>().join("-")
}
