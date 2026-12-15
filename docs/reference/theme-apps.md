# The apps that follow the theme

When the theme changes, these apps change with it: their colours, and for GTK, Qt and kitty also the
font and the icon theme. Which ones: `themeApps` in [your config](config.md#the-desktop). Hooking one
up: `./install.sh --apps <name>` ([how-to](../how-to/)). What each needs installed:
[requirements](requirements.md#the-apps-that-follow-the-theme). All of them follow unless turned
off, except the cursor: it's opt-in (`"cursor": true`; the install helper ticks it for you to choose).

| App | `themeApps` | When it changes | Set-up (the line the install helper adds) |
|---|---|---|---|
| kitty | `kitty` | at once | `include ${HOME}/.local/state/ostrobar/theme/kitty.conf` in `kitty.conf` |
| Hyprland's borders and tab groups | `hyprland` | at once | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/hyprland.lua")` at the end of `hyprland.lua` |
| GTK 3 apps | `gtk` | at once | none |
| GTK 4 / libadwaita apps | `gtk` | light/dark at once, the colours when the app restarts | none |
| Qt 5 and 6 apps, KDE apps | `qt` | after about 3 seconds | `hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")` in `hyprland.lua`, then log in again |
| Firefox, Floorp, Waterfox | `firefox`, `floorp`, `waterfox` | at once with the autoconfig, else at its next start | none (the bar links its theme into the profile; start the browser once first). Live changes: `sudo theming/apps/autoconfig/install.sh` |
| Zen | `zen` | the same | the same |
| LibreWolf | `librewolf` | at its next start (light/dark at once) | none (start it once first). No live changes: LibreWolf has an autoconfig of its own, and a browser takes one |
| Thunderbird | `thunderbird` | light/dark at once, the colours at its next start | none (start it once first) |
| Chromium, Chrome, Brave, Edge | `chromium`, `chrome`, `brave`, `edge` | at once | none: set to its GTK mode the next time it's closed (Edge: untested) |
| qutebrowser | `qutebrowser` | at once (light/dark for web pages at its next start) | four lines in `config.py` that source `~/.local/state/ostrobar/theme/qutebrowser.py` (or a new `config.py` that also loads `autoconfig.yml`) |
| starship | `starship` | at the next prompt | `export STARSHIP_CONFIG=~/.local/state/ostrobar/theme/starship.toml` in your shell's startup file, before starship's init |
| cava | `cava` | at once | `theme = 'ostrobar'` under `[color]` in cava's config |
| fastfetch | `fastfetch` | at its next run | none: with no config of your own, `~/.config/fastfetch/config.jsonc` is a link to the bar's (the ostrobar pill as the logo, the keys in the accent). With your own, copy the `"logo"` from `~/.local/state/ostrobar/theme/fastfetch.jsonc` into it. `ostrobar fetch` rolls the pill |
| nvim | `nvim` | at once | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/nvim.lua")` at the end of `init.lua` |
| yazi | `yazi` | in new yazi windows | none |
| mpv | `mpv` | at its next start | `include="~/.local/state/ostrobar/theme/mpv.conf"` in `mpv.conf` |
| swayimg | `swayimg` | in new swayimg windows | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/swayimg.lua")` in swayimg's `init.lua` |
| Snaps (picture viewer) | `snaps` | at once | none: `~/.config/snaps/style.css` is a link to the bar's (a `style.css` of your own is left alone) |
| Hyprland's own windows: hyprpolkitagent's password box, "not responding", the welcome and update windows | `hyprtoolkit` | at once, open ones too | none: `~/.config/hypr/hyprtoolkit.conf` is a link to the bar's (one of your own is left alone) |
| the cursor | `cursor` | at once (apps started from X11, XWayland: at their next start) | `hl.env("XCURSOR_THEME", "ostrobar-cursor")` and `hl.env("HYPRCURSOR_THEME", "ostrobar-cursor")` in `hyprland.lua`, after a cursor theme of your own. The bar colours an installed black-and-white cursor theme: Bibata-Modern-Classic if you have it, else Adwaita's, its body in the accent (or the colour `cursorColor` names, [config](config.md), or the theme's `cursor`) and its outline in the text colour (or `cursorOutline`) (into `~/.local/share/icons`); or an installed cursor theme as it is (`cursorTheme`, ⚙ → Theme, or the theme's `cursor.theme`) |
| hyprlock | `hyprlock` | at the next lock | `source = ~/.local/state/ostrobar/theme/hyprlock.conf` in `hyprlock.conf`, using its `$ob_*` values (`theming/apps/hyprlock/hyprlock.conf` shows how; the helper makes one when you have none) |
| the wallpaper | `wallpaper` | at once | hyprpaper started at login, its `hyprpaper.conf` pointing at `~/.local/state/ostrobar/theme/wallpaper`. Yours (config `wallpaper`, ⚙ → Theme), else the theme's own picture (downloaded once), else a gradient in its colours |
| the login screen (SDDM) | `sddm` | at its next start | ostrobar's SDDM theme, installed once with `sudo theming/apps/sddm/install.sh` (the install helper offers it, and SDDM itself when there's no login screen); the bar writes its colours, font, corners, words and wallpaper to `/var/lib/ostrobar-sddm`. `install.sh --remove` takes it out |

Programs in the terminal that use its 16 colours (rmpc, htop, fzf, ncmpcpp, aerc) follow kitty. Web
pages and mails keep their own colours. A config file of your own where the bar wants to put a link
is left alone, and the log says so.

## Following what's installed

After pacman installs or removes something (yay and paru use it too), the bar looks again. An app
counts as installed when its program is on your `PATH`.

| What happened | What the bar does |
|---|---|
| an app installed that's on in `themeApps` and new to the bar | asks once, in a notification: **Set up** (a terminal runs `./install.sh --apps` for it), **Leave it out** (`false` in your config), **Not now** (asks again a day later). What was there before the bar first looked isn't asked about |
| an app removed | takes it out of `themeApps` at once, with a quiet notification. Its own config files are left with the bar's line in them, so installed again, it's in the theme again at once, without asking |
| a package a pill needs removed | asks: **Take it off** (the pill off the bar, settings and all) or **Keep it** (asks no more while the same packages are missing) |
| installed some other way (Flatpak, AppImage, your own build) | sees nothing: run `./install.sh --apps <name>` yourself. One whose program isn't on your `PATH` is taken out of `themeApps` again |

Until you answer, ⚙ has a dot and the same choices. Only the entry in question changes in your
config, and a copy from before is kept.
