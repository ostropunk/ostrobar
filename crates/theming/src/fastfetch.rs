//! fastfetch: the bar's pill as its logo, and its keys in the accent. Read at each run.

use crate::{
    desk::{Desk, Done, write},
    logo,
    order::Order,
};
use serde_json::json;

const CONFIG: &str = "fastfetch.jsonc";
const LOGO: &str = "fastfetch-logo.txt";
const WIDTH: usize = 60;
/// Its own (`fastfetch --gen-config`): a config that names none shows the logo alone.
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

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let folder = desk.config.join("fastfetch");
    let link = folder.join("config.jsonc");
    let Some(order) = order else { return Ok(desk.unlink(&link, CONFIG)? | desk.unmake(&[CONFIG, LOGO])?) };
    let words = desk.templates.join("fastfetch/words.pgm");
    let words = std::fs::read(&words).map_err(|e| format!("{}: {e}", words.display()))?;
    let lines = logo::draw(&words, order, WIDTH)?;
    let color = |name| order.rgb(name).map(|[r, g, b]| format!("38;2;{r};{g};{b}"));
    let config = json!({
        "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
        "logo": {
            "type": "file-raw", "source": desk.out.join(LOGO), "width": WIDTH, "height": lines.len(),
            "padding": { "top": 1, "left": 2, "right": 3 },
        },
        // (a line that's too long is cut, not wrapped under the logo)
        "display": {
            "color": { "keys": color("accent")?, "title": format!("1;{}", color("highlight")?) },
            "disableLinewrap": true,
        },
        "modules": MODULES,
    });
    let mut changed = write(&desk.out.join(LOGO), &(lines.join("\n") + "\n"))?;
    changed |=
        write(&desk.out.join(CONFIG), &format!("// made by ostrobar, in the bar's theme\n{config:#}\n"))?;
    // (a config of the user's own is how it should be: it may take the logo from ours)
    let own = folder.join("config.json").exists() || link.exists() && !link.is_symlink();
    if !own {
        changed |= desk.link(&link, CONFIG)?;
    }
    Ok(changed)
}
