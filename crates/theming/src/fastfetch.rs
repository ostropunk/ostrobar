//! fastfetch, with the bar's pill as its logo, and its keys in the accent colour. fastfetch reads its config
//! each time it runs.

use crate::{
    desk::{ChangeResult, Desk, write_if_changed},
    logo::{self, DEFAULT_WIDTH},
    theme_request::ThemeRequest,
};
use serde_json::json;

const CONFIG: &str = "fastfetch.jsonc";
const LOGO: &str = "fastfetch-logo.txt";
/// fastfetch's usual modules, from `fastfetch --gen-config`. They have to be listed, because a config without
/// modules only shows the logo.
const MODULES: [&str; 29] = [
    "title",
    "separator",
    "os",
    "host",
    "kernel",
    "uptime",
    "packages",
    "shell",
    "display",
    "de",
    "wm",
    "wmtheme",
    "theme",
    "icons",
    "font",
    "cursor",
    "terminal",
    "terminalfont",
    "cpu",
    "gpu",
    "memory",
    "swap",
    "disk",
    "localip",
    "battery",
    "poweradapter",
    "locale",
    "break",
    "colors",
];

pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let folder = desk.config.join("fastfetch");
    let link = folder.join("config.jsonc");
    let Some(theme_request) = theme_request else {
        return Ok(desk.unlink(&link, CONFIG)? | desk.remove_files(&[CONFIG, LOGO])?);
    };
    let text_picture = logo::read_text_picture(&desk.templates)?;
    let lines = logo::draw_still_pill(&text_picture, theme_request, DEFAULT_WIDTH)?;
    let color = |name| theme_request.rgb(name).map(|[r, g, b]| format!("38;2;{r};{g};{b}"));
    let config = json!({
        "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
        "logo": {
            "type": "file-raw", "source": desk.output.join(LOGO), "width": DEFAULT_WIDTH, "height": lines.len(),
            "padding": { "top": logo::LINES_ABOVE, "left": logo::COLUMNS_BESIDE, "right": 3 },
        },
        // A line that is too long is cut off. Otherwise it would continue below the logo.
        "display": {
            "color": { "keys": color("accent")?, "title": format!("1;{}", color("highlight")?) },
            "disableLinewrap": true,
        },
        "modules": MODULES,
    });
    let mut has_changed = write_if_changed(&desk.output.join(LOGO), &(lines.join("\n") + "\n"))?;
    has_changed |= write_if_changed(
        &desk.output.join(CONFIG),
        &format!("// made by ostrobar, in the bar's theme\n{config:#}\n"),
    )?;
    // If the user has a config of their own, there is no error. It can still use the logo that is made here.
    let has_own_config = folder.join("config.json").exists() || link.exists() && !link.is_symlink();
    if !has_own_config {
        has_changed |= desk.link(&link, CONFIG)?;
    }
    Ok(has_changed)
}
