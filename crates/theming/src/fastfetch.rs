//! fastfetch, with the bar's pill as its logo, and its keys in the accent colour. fastfetch reads its config
//! each time it runs.

use crate::{
    desk::{Desk, Done, write},
    logo::{self, WIDTH},
    order::Order,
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

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let folder = desk.config.join("fastfetch");
    let link = folder.join("config.jsonc");
    let Some(order) = order else { return Ok(desk.unlink(&link, CONFIG)? | desk.unmake(&[CONFIG, LOGO])?) };
    let words = logo::words(&desk.templates)?;
    let lines = logo::draw(&words, order, WIDTH)?;
    let color = |name| order.rgb(name).map(|[r, g, b]| format!("38;2;{r};{g};{b}"));
    let config = json!({
        "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
        "logo": {
            "type": "file-raw", "source": desk.out.join(LOGO), "width": WIDTH, "height": lines.len(),
            "padding": { "top": logo::ABOVE, "left": logo::BESIDE, "right": 3 },
        },
        // A line that is too long is cut off. Otherwise it would continue below the logo.
        "display": {
            "color": { "keys": color("accent")?, "title": format!("1;{}", color("highlight")?) },
            "disableLinewrap": true,
        },
        "modules": MODULES,
    });
    let mut changed = write(&desk.out.join(LOGO), &(lines.join("\n") + "\n"))?;
    changed |=
        write(&desk.out.join(CONFIG), &format!("// made by ostrobar, in the bar's theme\n{config:#}\n"))?;
    // If the user has a config of their own, there is no error. It can still use the logo that is made here.
    let own = folder.join("config.json").exists() || link.exists() && !link.is_symlink();
    if !own {
        changed |= desk.link(&link, CONFIG)?;
    }
    Ok(changed)
}
