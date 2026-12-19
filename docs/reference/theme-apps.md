# The apps that follow the theme

When the bar's theme changes, these change with it. `"themeApps"` in your config leaves one out: `"kitty": false`.
It then goes back to its own colours.

The bar fills the templates in `theming/` and writes them to `~/.local/state/ostrobar-rs/theme/` (`THEME/` below).
An app finds its file by a line in its own config, or by a link the bar makes. A file or link of your own in that place
is left alone, and the log says so.

`ostrobar-rs setup` asks which apps follow, gets those you choose and don't have, and adds their lines. It only tells you the line for
starship, nvim, a hyprlock or cava config with colours of its own, and swayimg without a config.

⚙ → Apps in the theme lists those that are installed, each with a switch, and the line that one still needs, to copy.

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
| qutebrowser | `qutebrowser` | at once | `config.source(…)` in `config.py`, as ⚙ shows it |
| swayimg | `swayimg` | in new windows | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar-rs/theme/swayimg.lua")` in `init.lua` |
| Snaps | `snaps` | at once | nothing |
| Hyprland's own windows | `hyprtoolkit` | at once | nothing |
| Firefox, LibreWolf, Floorp, Waterfox, Zen | `firefox`, `librewolf`, `floorp`, `waterfox`, `zen` | light or dark at once, colours at its next start (at once with the autoconfig, not LibreWolf) | nothing: start it once first |
| Thunderbird | `thunderbird` | the same | nothing: start it once first |
| Chromium, Chrome, Brave, Edge | `chromium`, `chrome`, `brave`, `edge` | at once, through GTK | nothing: it's set up the first time the bar starts, or its theme changes, while the browser is closed |
| fastfetch | `fastfetch` | at its next run | nothing. With a config of your own: take `"logo"` from `THEME/fastfetch.jsonc` |
| hyprlock | `hyprlock` | at the next lock | `source = THEME/hyprlock.conf` in `hyprlock.conf`, and its `$ob_…` values where you want them |
| the cursor | `cursor` | at once (apps that draw their own: at their next start) | `"cursor": true`: it's off unless you turn it on. `hl.env("XCURSOR_THEME", "ostrobar-cursor")` and the same for `HYPRCURSOR_THEME` in `hyprland.lua` |
| the wallpaper | `wallpaper` | at once | `hyprpaper` running, with `THEME/wallpaper` as its picture in `hyprpaper.conf` |
| the login screen | `sddm` | at its next start | `sudo theming/apps/sddm/install.sh` |

Only `~/.config` is taken for your desktop. With `XDG_CONFIG_HOME` somewhere else the files are written, but no running app is told:
`OSTROBAR_LIVE=1` in the bar's environment tells them too.

The apps' fonts and icons are the theme's `"desktop"`; `"fonts"` in your config goes before it.

## Firefox and its kin, at once

Without more they take a new theme at their next start. The autoconfig, put in by root, loads the colours again when they change:

```sh
sudo theming/apps/autoconfig/install.sh            # ostrobar-rs setup offers it
sudo theming/apps/autoconfig/install.sh --remove
```

It reads only the profile's `chrome/ostrobar.css`. A pacman hook puts it back after each update of the browser. For the packages `firefox`,
`zen-browser-bin`, `floorp-bin` and `waterfox-bin`.

## A template

| In it | Becomes |
|---|---|
| `{{accent}}` | a colour of the theme, `#rrggbb` |
| `{{accent:hex}}`, `{{accent:rgb}}`, `{{accent:dim}}` | `rrggbb`, `r,g,b`, and a darker one |
| `{{font}}`, `{{monoFont}}`, `{{fontSize}}`, `{{barFont}}`, `{{icons}}` | fonts and icon theme |
| `{{theme}}`, `{{scheme}}`, `{{nvim}}`, `{{adw}}` | its name, `light` or `dark`, its nvim colour scheme, the adw-gtk3 it's over |

A new app: its template in `theming/`, and a line in `ALL` in `crates/theming/src/apps.rs` and in `reach.rs` (how it's found, its packages, and the line it needs).

## The cursor

[Bibata](https://github.com/ful1e5/Bibata_Cursor), drawn in your theme's colours: as vectors for Hyprland, as pictures from 20 to 96 px for apps
that draw their own. The first time, its drawings are fetched from GitHub (210 KB, one fixed version) into `~/.local/share/ostrobar-rs/cursor`.
Without a network the cursor stays as it is, and it's tried again at the next start or theme. A copy in `theming/cursor/` is used instead,
if there is one.

⚙ → Theme turns it on and lists the installed ones.

| In `config.json` | |
|---|---|
| `cursorColor`, `cursorOutline` | `"orange"` or another colour of the theme, or `"#FFB000"`. `""`: the theme's |
| `cursorTheme` | An installed cursor theme, used as it is |

A theme's file can have them too: `"cursor": { "color", "outline", "theme" }`. Yours win.

## The wallpaper

The first of these that there is:

1. an [automation](../how-to/automations.md)'s, while it holds
2. yours: `"wallpaper": { "pictures": { "nord/dark": "~/Pictures/nord.png" } }`. Instead of `nord/dark`: `nord`, `light`, `dark` or `default`.
   A folder: one of its pictures, always the same one for a theme
3. the theme's own (`"wallpaper": { "url" }` in its file), fetched the first time the theme is used and kept in `~/.local/share/ostrobar-rs/wallpapers`
4. a gradient in the theme's colours

Other pills can send one (a screenshot): turn it on in ⚙ → Pills → Settings. It becomes yours for the theme you wear.

⚙ → Theme shows it, and sets yours for the theme you wear. With `"wallpaper": false` in `"themeApps"` it's your `default`.
