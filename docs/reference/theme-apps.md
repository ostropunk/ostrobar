# The apps that follow the theme

When the bar's theme changes, these change with it. `"themeApps"` in your config leaves one out: `"kitty": false`.
It then goes back to its own colours.

The bar fills the templates in `theming/` and writes them to `~/.local/state/ostrobar-rs/theme/` (`THEME/` below).
An app finds its file by a line in its own config, or by a link the bar makes. A file or link of your own in that place
is left alone, and the log says so.

| App | `themeApps` | It changes | You add |
|---|---|---|---|
| kitty | `kitty` | at once | `include THEME/kitty.conf` in `kitty.conf` |
| Hyprland's borders and groups | `hyprland` | at once | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar-rs/theme/hyprland.lua")` last in `hyprland.lua` |
| GTK 3 (needs adw-gtk3) | `gtk` | at once | nothing |
| GTK 4, libadwaita | `gtk` | light or dark at once, colours at its next start | nothing |
| Qt 5 and 6, KDE's apps (need qt5ct, qt6ct-kde) | `qt` | after about 3 s | `hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")` in `hyprland.lua` |
| starship | `starship` | at the next prompt | `STARSHIP_CONFIG=THEME/starship.toml` in your shell's start-up file |
| cava | `cava` | at once | `theme = 'ostrobar'` under `[color]` in its config |
| nvim | `nvim` | at once | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar-rs/theme/nvim.lua")` last in `init.lua` |
| yazi | `yazi` | in new windows | nothing |
| mpv | `mpv` | at its next start | `include="THEME/mpv.conf"` in `mpv.conf` |
| qutebrowser | `qutebrowser` | at once | `config.source("THEME/qutebrowser.py")` in `config.py` |
| swayimg | `swayimg` | in new windows | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar-rs/theme/swayimg.lua")` in `init.lua` |
| Snaps | `snaps` | at once | nothing |
| Hyprland's own windows | `hyprtoolkit` | at once | nothing |

Not there yet: the browsers and Thunderbird, fastfetch, the cursor, the wallpaper, hyprlock and the login screen.

The apps' fonts and icons are the theme's `"desktop"`; `"fonts"` in your config goes before it.

## A template

| In it | Becomes |
|---|---|
| `{{accent}}` | a colour of the theme, `#rrggbb` |
| `{{accent:hex}}`, `{{accent:rgb}}`, `{{accent:dim}}` | `rrggbb`, `r,g,b`, and a darker one |
| `{{font}}`, `{{monoFont}}`, `{{fontSize}}`, `{{barFont}}`, `{{icons}}` | fonts and icon theme |
| `{{theme}}`, `{{scheme}}`, `{{nvim}}`, `{{adw}}` | its name, `light` or `dark`, its nvim colour scheme, the adw-gtk3 it's over |

A new app: its template in `theming/`, and a line in `ALL` in `crates/theming/src/apps.rs`.
