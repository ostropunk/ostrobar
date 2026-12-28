# Themes in your other apps

When you change the bar's theme, many of your other apps can change with it: the terminal, the browser, the lock screen and more.

## Choose the apps

`ostrobar setup` asks which apps should follow the theme, and prepares them for you.

To change it later, click ⚙ and choose **Themed apps**. Each installed app has a switch. If an app needs a line in its own settings, it is shown there,
ready to copy. An app that you turn off goes back to its own colours.

## The apps

Most apps change at once. Those in the second table change the next time you start them.

### Change at once

| App | Notes |
|---|---|
| kitty | Needs [a line](#lines-to-add) |
| Hyprland's window borders | Needs [a line](#lines-to-add) |
| Hyprland's own windows | |
| GTK 3 apps | Need the theme adw-gtk3. The Arch package is `adw-gtk-theme` |
| Qt and KDE apps | Need qt5ct and qt6ct-kde, and [a line](#lines-to-add). They change after about 3 seconds |
| Chromium, Chrome, Brave, Edge | The browser must be closed the first time, when the bar starts or the theme changes |
| cava | Needs [a line](#lines-to-add) |
| Neovim | Needs [a line](#lines-to-add) |
| qutebrowser | Needs a line, shown in ⚙ |
| Apertiph | |
| Starship | Needs [a line](#lines-to-add). Changes at the next prompt |
| hyprlock (the lock screen) | Needs [a line](#lines-to-add). Changes the next time you lock |
| The login screen (SDDM) | Let the set-up do it, or run `sudo /usr/share/ostrobar/theming/apps/sddm/install.sh`. If you used the install script, it is under `/usr/local/share`. Changes the next time it is shown |

### Change the next time you start them

| App | Notes |
|---|---|
| Firefox, LibreWolf, Floorp, Waterfox, Zen, Thunderbird | Start the app once first. Light or dark changes at once, and the colours at the next start. [Make the colours change at once](#firefox-and-its-kin-at-once) |
| GTK 4 apps | Light or dark changes at once, and the colours at the next start |
| yazi | |
| mpv | Needs [a line](#lines-to-add) |
| swayimg | Needs [a line](#lines-to-add) |
| fastfetch | If you have your own settings for it, copy `"logo"` from `~/.local/state/ostrobar/theme/fastfetch.jsonc` |

[The cursor](#the-cursor) and [the wallpaper](#the-wallpaper) can follow the theme too.

## Lines to add

The set-up adds these for you, except for Starship and Neovim, where it only shows the line. It also only shows the line if you already have
a `hyprlock.conf`, your own colours in cava, or no settings file for swayimg.

Where it says `THEME`, write `~/.local/state/ostrobar/theme`.

| App | File | Line |
|---|---|---|
| kitty | `kitty.conf` | `include THEME/kitty.conf` |
| Hyprland | `hyprland.lua`, last | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/hyprland.lua")` |
| Qt and KDE apps | `hyprland.lua` | `hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")` |
| Starship | Your shell's start-up file, before the line that starts Starship | `export STARSHIP_CONFIG=THEME/starship.toml` |
| cava | Its settings file, under `[color]` | `theme = 'ostrobar'` |
| Neovim | `init.lua`, last | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/nvim.lua")` |
| mpv | `mpv.conf` | `include="THEME/mpv.conf"` |
| swayimg | `init.lua` | `pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/theme/swayimg.lua")` |
| hyprlock | `hyprlock.conf` | `source = THEME/hyprlock.conf`. Then use its `$ob_…` colours where you want them |

Keep your own settings for Starship in `~/.config/starship.toml`, and write `palette = "ostrobar"` there. The bar copies that file to its own and adds the colours. You can then use the theme's colours there by name, such as `accent`.

If you already have a theme file of your own where the bar would put one, yours is kept. `ostrobar log` tells you.

## Firefox and its kin, at once

Firefox and similar browsers normally get new colours the next time they start. A small add-on for the whole system makes them change at once. The set-up offers
it, or you can install it yourself from the bar's source:

```sh
sudo theming/apps/autoconfig/install.sh            # install
sudo theming/apps/autoconfig/install.sh --remove   # remove
```

It works with the Arch packages `firefox`, `zen-browser-bin`, `floorp-bin` and `waterfox-bin`, not with LibreWolf. It only reads the file with the bar's colours,
and is put back by itself when the browser is updated.

## The cursor

The cursor can be drawn in the theme's colours. It is off until you turn it on under ⚙ → **Theme**. You can also choose another cursor that you have installed
there.

It needs these lines in `hyprland.lua`:

```lua
hl.env("XCURSOR_THEME", "ostrobar-cursor")
hl.env("HYPRCURSOR_THEME", "ostrobar-cursor")
```

Some apps change their cursor only when you restart them.

You can also choose its colours in `config.json`:

| Setting | What to write |
|---|---|
| `cursorColor`, `cursorOutline` | A colour from the theme, such as `"orange"`, or your own, such as `"#FFB000"` |
| `cursorTheme` | The name of an installed cursor theme, to use it as it is |

The drawings are [Bibata](https://github.com/ful1e5/Bibata_Cursor). They are downloaded from GitHub the first time (210 KB). If you are offline, your cursor stays as it is and
the bar tries again later.

## The wallpaper

Choose a wallpaper for the current theme under ⚙ → **Theme**. Each theme can have its own.

It needs the program hyprpaper, with `THEME/wallpaper` as the picture in `hyprpaper.conf`. The set-up prepares this.

You can also choose pictures in `config.json`:

```json
{ "wallpaper": { "pictures": {
    "nord/dark": "~/Pictures/nord.png",
    "light": "~/Pictures/sunny/",
    "default": "~/Pictures/mountain.png"
} } }
```

- Write a theme (`nord/dark` or `nord`), `light`, `dark` or `default`.
- If you give a folder, one of its pictures is used, always the same one for each theme.

The bar uses the first of these that exists:

1. the wallpaper from an [automation](../how-to/automations.md), while it is active
2. your own picture
3. the theme's picture, downloaded the first time you use the theme
4. a plain gradient in the theme's colours

If the wallpaper doesn't follow the theme, `default` is used for all themes.

Another pill can send a picture to use as wallpaper, such as a screenshot. Turn on [`settings.wallpaper`](../how-to/pills-together.md) first.

## In the settings file

The apps are under `"themeApps"` in `config.json`. All of them follow the theme unless you write `false`, except the cursor, which needs `true`:

```json
{ "themeApps": { "kitty": false, "cursor": true } }
```

The names are `kitty`, `hyprland`, `hyprtoolkit` (Hyprland's own windows), `gtk`, `qt`, `starship`, `cava`, `nvim`, `yazi`, `mpv`, `qutebrowser`, `swayimg`, `apertiph`,
`firefox`, `librewolf`, `floorp`, `waterfox`, `zen`, `thunderbird`, `chromium`, `chrome`, `brave`, `edge`, `fastfetch`, `hyprlock`, `cursor`, `wallpaper` and `sddm`.

Apps use the fonts and icons that the theme chooses. `"fonts"` in your `config.json` goes before the theme's.

## Add support for another app

This is for developers. The bar makes a colour file for each app from a template in `theming/`. To add an app, write its template. Then add the app in two files: to `ALL` in
`crates/theming/src/apps.rs`, and to `reach.rs`. The second knows how to find the app, its packages and the line it needs.

| In the template | Becomes |
|---|---|
| `{{accent}}` | One of the theme's colours, as `#rrggbb` |
| `{{accent:hex}}`, `{{accent:rgb}}`, `{{accent:dim}}` | The colour as `rrggbb`, as `r,g,b`, and a darker version |
| `{{font}}`, `{{monoFont}}`, `{{fontSize}}`, `{{barFont}}`, `{{icons}}` | The fonts and the icon theme |
| `{{theme}}`, `{{scheme}}` | The theme's name, and `light` or `dark` |
| `{{nvim}}`, `{{adw}}` | The theme's Neovim colours, and the adw-gtk3 theme it builds on |

The files are written to `~/.local/state/ostrobar/theme`. If `XDG_CONFIG_HOME` is not `~/.config`, running apps aren't told about a new theme, unless the bar runs with
`OSTROBAR_LIVE=1`.
