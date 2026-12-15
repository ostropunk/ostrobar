# Architecture

How ostrobar works inside: the bar and its windows, the keyboard, themes and automations, how other apps
take the theme, and how your own pills are found. Each pill's own internals are in its README
("How it works"). The rules the code keeps, and how to test: [developing.md](../developing.md).

## One process

One Quickshell process runs every bar: `shell.qml` makes a `Bar.qml` window for each monitor and
edge (`"<monitor> <edge>"` strings, so a config change doesn't remake them). The pills' backends
are singletons, loaded once and shared by every bar; only the pills' views are per window. What
that costs: [resources](../reference/resources.md).

## The bar window

One `PanelWindow` per monitor. It reserves only the bar strip (`exclusiveZone`), but the window
itself is taller, so cards and panels have room to open. An input mask lets clicks through
everywhere except where something is drawn.

`shell.qml` makes one for every monitor that `config.json` doesn't turn off. The bar is three rows
of boxes, built from `config.json` ([the config](../reference/config.md#the-bars-rows); `Config.layoutFor(monitor)` gives that monitor's rows):
a row from the left edge, the centre, and a row against the right edge. Each box is a `ConfigBox`:
a `PillBox` that makes its pills from their names, with their settings. In the centre the middle
box is centred (with an even number, the gap between the two middle ones) and the others are
chained outwards from it, 4 px apart.

Every `PillBox` registers itself with the bar window. From that list the bar works out:

| What | How |
|---|---|
| input mask | each box's card (which includes the box), bridge, panel and popups |
| keyboard focus | `Exclusive` if a pill's peek wants the keyboard (the launcher's search field), `OnDemand` if a pill is pinned or needs it (a reply box), otherwise none; while the keyboard drives the bar (below), `OnDemand` and never exclusive |
| window height | the bar strip at rest; `barHeight + 900` (or as far down as a box reaches: the mail client full screen) while something may open (`roomWanted`: a card pill hovered, a card or panel open, ⋯ open, the keyboard on the bar), and for 1.2 s after (`roomHeld`): a window that tall all the time cost ~7-8 MB per bar on each monitor; it grows before a hovered card's first frame. The compositor is asked not to animate those resizes (`elements/Compositor.qml`; Hyprland stretched and slid the bar on each hover) |
| one card at a time | when a box opens something, every other box closes |
| hover while pinned | while one box is pinned, hovering the others opens nothing |
| popups | `anyCardOpen` tells the notification popups to wait; `popupWindow`: while config `"captures"` treats the bar and the notifications differently (`Captures.qml`), a second layer window, `ostrobar-popups`, holds every box's popups at the same place on the screen (its own input mask; `OnDemand` keyboard for a reply), so Hyprland's `no_screen_share` can take one and not the other; `windows` (both) for the focus grabs |

That coordination is a small contract, which `PillBox` uses only if the window provides it.
A box also works on its own in any other window:

| Window member | Used for |
|---|---|
| `registerBox(b)`, `unregisterBox(b)` | the list of boxes |
| `boxOpened(b)` | b opened something: close the others |
| `blocksHover(b)` | true while something else is pinned |
| `anyCardOpen` | any box open (popups wait) |

## The keyboard (Super+B)

All in `elements/BarNav.qml` (`nav*`), one for each bar; the pills read where it is from their window. The pills it visits and what it treats as a button, slider or field are
in [the framework](../reference/framework.md#the-keyboard). Besides that:


- **Outline**: the box being navigated is `lit`. A card gets a frame (`MorphCard`); a panel one
  path round box, bridge and panel (`PillBox`). A morphing pill's card (`CardPill.morph`) is framed
  from the pill onwards (`litLeft` / `litRight`).
- **Grabs**: while it's on, the pills' own click-outside grabs rest and the bar's stands for all.
  The bar takes the keyboard exclusively for a moment (`navClaiming`), then on demand: holding it
  exclusively clears a focus grab (see [Pitfalls](../developing.md#pitfalls)).

Lists scroll along (rows scrolled away count, and are scrolled in when reached). `ipc call bar
navKey left|right|up|down|space|enter|esc|type:<text>` drives it without key presses (for tests).

## A bar on the bottom edge

`Bar.qml` anchors to its edge and draws everything in a `stage` turned upside down (a `Scale` with
`yScale: -1`), so cards, panels and popups open away from the edge with the same code. What has to
read the right way up is turned back where it's drawn (`flipped` in `PillBox`, `MorphCard`,
`BridgeCard`, the popups); the input mask is mirrored by `regionY()`. A morphing pill gets
`tabRect` / `bodyRect` in its own upright coordinates. The keyboard's ↑/↓ swap meaning.

## Themes, the look and the automations

- `Theme.qml` reads `themes/<scheme>/<variant>.json` and its `inherits` (one level), and resolves
  every colour name: a role → a colour name → the palette → `#rrggbb` (`Theme.pick`). A missing
  colour is magenta and logged; a missing icon `?` (unless the caller gives a fallback).
- Another variant's colours without switching to it: `Theme.variantOf("light" | "dark")` names the
  scheme's variant of that kind (the one last on, else the first; `""` if it has none) and
  `Theme.colourIn(name, role)` reads a colour from its file as Catalog has it (`""` if it doesn't say).
  The map's light/dark switch uses them.
- A switch by command is remembered in the state folder until `config.json`'s `"theme"` changes.
- `Theme.size(key, fallback)` reads `config.json`'s `look` first, then the theme. Look values are
  held to `Theme.lookRanges` (All settings' sliders' ranges).
- `Catalog.qml` lists the themes and languages (one `find`, again on `Catalog.refresh()`; each
  theme file read once, for everyone).
- **Automations** (`elements/Automations.qml`) are checked every 30 s (so also after a suspend). An automation applies
  when its time starts, like `ipc call theme set`; a change by hand holds until the next start (or,
  for `dnd`, end), across restarts too (`Theme.automationStamp`, `automations.json` in the state folder).
  Editing the automations applies the ones whose time it is again. The first time the automations run outside
  every `dnd` automation's time, a do not disturb set by hand stays. `dnd` goes through Share
  (`do-not-disturb`, to whoever takes it), the weather is Share's `weather` question. Sun times are worked out for
  `Location` (no network; the same formula as `weather.py`).
- **The night light**: `hyprctl hyprsunset` (hyprsunset started with `--identity`). hyprsunset
  forgets it when it restarts, so the bar sets it again at every start of its own, and tries again
  every 30 s while hyprsunset isn't up. The bar watches Hyprland's window events (for the
  exceptions) only while an automation warms the screen, and reads the windows before it warms (no flash).
- An automation's `wallpaper` reaches `apply.py` as `Theme.automationWallpaper`.

## The apps in the theme


`theming/` has a template per app and `apply.py`, which fills them in. `Theme.qml` runs it at start
and whenever the theme changes (a switch, an edit of the theme file), with every colour in the
theme's `colors`, resolved, and whether it's light. It writes each app's file to
`~/.local/state/ostrobar/theme/` and reloads the app, but only when the file comes out different.
An app turned off in `themeApps` gets its files removed and is reloaded, back on its own colours.
Its output goes to the bar's log (`theme → kitty: gruvbox/dark`).

| App | Template | Picked up by | Reload |
|---|---|---|---|
| kitty | `theming/kitty.conf` | `include ${HOME}/.local/state/ostrobar/theme/kitty.conf` after the theme in `kitty.conf` | `SIGUSR1` to every kitty (live) |
| Hyprland | `theming/hyprland.lua` | `pcall(dofile, …/hyprland.lua)` after the look in `hyprland.lua` | `hyprctl eval 'dofile(…)'` (live) |
| GTK 3 | `theming/gtk3.css` | the GTK theme `Ostrobar` (`~/.local/share/themes/Ostrobar`, its `gtk-3.0/gtk.css` a link to `gtk-3.css`): adw-gtk3 or adw-gtk3-dark with the bar's colours | the theme name to adw-gtk3 and back (gsettings, `settings.ini`): open windows follow (live) |
| GTK 4 / libadwaita | `theming/gtk4.css` | `~/.config/gtk-4.0/gtk.css`, a link to `gtk-4.css` | `color-scheme` prefer-light / prefer-dark (live); the colours when an app starts |
| Qt 6, KDE apps | `theming/qt.colors` (a KDE colour scheme) | qt6ct-kde: `color_scheme_path` in `~/.config/qt6ct/qt6ct.conf`, alternating `qt-1.colors` / `qt-2.colors` | qt6ct's watcher on its folder (live, ~3 s) |
| Qt 5 | `theming/qt5ct.conf` (a qt5ct colour scheme) | qt5ct: `color_scheme_path` in `~/.config/qt5ct/qt5ct.conf` | qt5ct's watcher on its folder (live, ~3 s) |
| starship | `theming/starship.toml` (its `[palettes.ostrobar]`) | `~/.config/starship.toml` with this palette in place of its own (Everforest), written here; `.bash_profile` sets `STARSHIP_CONFIG` to it | read at every prompt (live, from the next prompt; a shell started before the file existed keeps `~/.config/starship.toml`) |
| cava | `theming/cava` (a cava theme: a gradient from the accent through the highlight to the warning colour) | `~/.config/cava/themes/ostrobar` (a link, git-ignored), `theme = 'ostrobar'` in cava's config | `SIGUSR2` (live) |
| nvim | `theming/nvim.lua` | `init.lua` runs it after the plugins; the colour scheme is the theme's own (`"desktop": { "nvim": "catppuccin-latte" }` in each variant), the plugins in `lua/plugins/colorschemes.lua` | every open nvim runs it through its server socket (`$XDG_RUNTIME_DIR/nvim.*.0`, `--remote-expr`: nothing typed into it) (live) |
| hyprlock | `theming/hyprlock.conf` (`$ob_*` values: font, text, field, accent → highlight border, warning, error) | `source = ~/.local/state/ostrobar/theme/hyprlock.conf` in `hyprlock.conf`, after its own Everforest values; off: the file stays, empty (a missing source would be an error) | read at every lock |
| wallpaper | (none: chosen by `apply.py`) an automation's `"wallpaper"` (by time, days, weather) first, then `config.json` `"wallpaper"` `pictures` (your own per theme / scheme / light / dark / default, a file or a folder, used as they are), else a gradient in the theme's colours (made into `~/.cache/ostrobar/wallpapers`, 40 kept) | `hyprpaper.conf`'s path is the link `~/.local/state/ostrobar/theme/wallpaper` (right from login) | `hyprctl hyprpaper wallpaper ",<file>"` (live), also when hyprpaper shows another one |
| Firefox (LibreWolf, Floorp, Waterfox: the same files, `like="firefox"`) | `theming/mozilla.css` (`--ob-*` colours) + `theming/firefox.css` (Firefox's colours from them) | the profile's `chrome/ostrobar.css` (a link to `firefox.css`), imported by `userChrome.css` / `userContent.css` (`theming/apps/firefox`, linked into the profile with `user.js` by `apply.py`) and loaded again by the autoconfig (`theming/apps/autoconfig`) | the autoconfig loads the file again when it changes (live, ≤ 1 s); without it at Firefox's next start (light / dark live) |
| Zen | `theming/mozilla.css` (`--ob-*` colours) + `theming/zen.css` (Zen's colours from them) | the profile's `chrome/ostrobar.css` (a link to `zen.css`), imported by `userChrome.css` / `userContent.css` (`theming/apps/zen`, linked into the profile with `user.js` by `apply.py`; off: our links go) and loaded again by the autoconfig (`theming/apps/autoconfig`) | the autoconfig loads the file again when it changes (live, ≤ 1 s); without it at Zen's next start (light / dark live) |
| Thunderbird | `theming/mozilla.css` (`--ob-*` colours) + `theming/thunderbird.css` (Thunderbird's colour tokens from them) | the profile's `chrome/ostrobar.css` (a link to `thunderbird.css`), imported by `userChrome.css` / `userContent.css` (`theming/apps/thunderbird`, linked into the profile with `user.js` by `apply.py`) | at its next start (light / dark live) |
| fastfetch | none: `commands/fetch.py` draws the pill in the theme's colours | `fastfetch-logo.txt` (the still pill) and `fastfetch.jsonc` (it as the logo, the keys in the accent, the title in the highlight); `~/.config/fastfetch/config.jsonc` a link to it when you have no config of your own | read at every run |
| yazi | `theming/yazi.toml` (a flavor) + `theming/yazi.tmTheme` (code previews) | the flavor `~/.config/yazi/flavors/ostrobar.yazi` (a link to `yazi/` here); `theme.toml`'s `[flavor]` set to it for dark and light, the lines it had kept in `yazi-flavor.toml` and put back when it's off | new yazi windows (read at start) |
| Chromium, Chrome, Brave, Edge (`chromium_kin`: each its config folder and process name) | (none) its GTK mode: `extensions.theme.system_theme` 1 and `browser.theme.color_scheme2` 0 (the system's light / dark) in each profile's `Preferences`, set only while the browser is closed (it writes the file when it quits); the values before kept in `<app>-before.json` and put back when it's off | GTK mode follows the Ostrobar GTK theme (live) |
| swayimg | `theming/swayimg.lua` (text, the window, the gallery, marks; colours as `0xAARRGGBB`) | `pcall(dofile, …/swayimg.lua)` in `~/.config/swayimg/init.lua`; off: the file goes, and `pcall` lets swayimg start without it | new swayimg windows |
| Snaps | `theming/gtk4.css` (libadwaita's colours, this theme only), as `snaps.css` | `~/.config/snaps/style.css`, a link to it (made only when `snaps` is installed); off: the link and the file go | at once: Snaps reads the file again when it changes |
| hyprtoolkit (hyprpolkitagent, hyprland-guiutils) | `theming/hyprtoolkit.conf` (colours, fonts, icon theme) | `~/.config/hypr/hyprtoolkit.conf`, a link to it; off: the link and the file go | at once: a program watches the link itself, not the file behind it, so `apply.py` renames a new link over the old one |
| qutebrowser | `theming/qutebrowser.py` (`c.colors.*`: tabs, status bar, completion, hints, prompts, messages, downloads, the context menu; the theme's monospace font; `preferred_color_scheme`) | `config.py` runs `config.source()` on it when it's there | `qutebrowser :config-source` when one is running (`--clear` when it's off) (live; `preferred_color_scheme` at the next start) |
| mpv | `theming/mpv.conf` (the OSD: font, text, outline, box, selection), `theming/mpv-osc.conf` (the on-screen controller), `theming/mpv-console.conf` (console and menus) | `include=` in `~/.config/mpv/mpv.conf`; `~/.config/mpv/script-opts/osc.conf` and `console.conf` link here; off: `mpv.conf` stays, empty, the links go | at mpv's next start |

**GTK 4 / libadwaita** reads `gtk.css` only when an app starts. So the file holds the colours of the
last dark theme and of the last light theme, each in `@media (prefers-color-scheme: …)`, and the
switch flips `color-scheme`, which open apps follow at once. An open app shows the new theme's
colours if it was started after that theme was last on, plain Adwaita in the new scheme otherwise,
and the new theme once it's restarted. The apps here: Nautilus, zenity; GTK 3: gedit, blueman,
nwg-look, the portal's file dialog. `apply.py` removes theme links an older setup left in
`~/.config/gtk-4.0` (they would win over this), and leaves a `gtk.css` that's a file of your own alone
(it says so in the log).

**Qt**: `QT_QPA_PLATFORMTHEME=qt5ct` (`hyprland.lua`) makes Qt 5 apps load qt5ct and Qt 6 apps
qt6ct-kde, which answers to that name too; an app started before it was set (at login) keeps its
own look until it's restarted. `apply.py` sets only `custom_palette`, `color_scheme_path`,
`icon_theme` and the `[Fonts]` in `qt6ct.conf` / `qt5ct.conf` (the style … stays as set in qt6ct / qt5ct) and
writes the file whole into place, which the tools' folder watchers notice. qt6ct-kde hands the KDE
colour scheme to KDE apps (Dolphin, KDE Connect) as well; they keep a scheme they've read by its
path, hence the two alternating names. Window is the chrome (toolbars, sidebars) and View / Base
the content, as in GTK. Apps here: Dolphin, KDE Connect, KeePassXC (Qt 6); VLC, smplayer (Qt 5).

**Firefox, its forks and Zen** read `userChrome.css` and what it imports only at start, so for live colours
they also take them through Firefox's autoconfig: `theming/apps/autoconfig/ostrobar.cfg`, installed
into each browser's folder by `sudo theming/apps/autoconfig/install.sh` (offered by
`commands/install.py`; for Arch's firefox in `/usr/lib/firefox` and the AUR's zen-browser-bin in
`/opt/zen-browser-bin`, floorp-bin in `/usr/lib/floorp` and waterfox-bin in `/opt/waterfox`,
whichever are there, but never one with an autoconfig of its own: LibreWolf's `librewolf.cfg`; a
browser takes only one) (and put back after every upgrade by a pacman hook),
loads the profile's `ostrobar.css` as a user style sheet and again whenever it changes. It runs no
other code and reads only that file, as CSS (no more than `userChrome.css` can do); the hook copies
only from root's copy in `/usr/local/share/ostrobar-autoconfig`, never from a home folder; and the
colours are inside `@-moz-document url-prefix("chrome:"), url-prefix("about:")`, so web pages can't
read them. `ostrobar.css` holds the last dark and the last light theme's `--ob-*` colours, each in
`@media (prefers-color-scheme: …)`, and `user.js` puts Zen's browser and page themes on "system".
`userChrome.css` / `userContent.css` import `ostrobar.css` too, in a cascade layer
(`@import … layer(at-start)`): without the autoconfig that gives the colours at the next start, and
with it the autoconfig's newer, unlayered copy wins over the one read at start (unlayered beats
layered; tested on Firefox 160 and Zen). It has to stay a user sheet: an author sheet can't use
`@-moz-document`. Their CSS uses only the `--ob-*` roles (`--ob-bg-dim` is `{{bg:dim}}`, the frame
around the pages): `theming/firefox.css` and `theming/zen.css`, put into each scheme's block of
`ostrobar.css` like Thunderbird's (below), so with the theme off the browser has its own look, and
so does a scheme without a theme yet (no `var()` left without its colour); the window rules are on `#main-window` only, since its own pages (settings) draw
their buttons from the same variables. `user.js` sets `ui.systemUsesDarkTheme` to `""`: as a number it would override
the system, and a string (it has no default, so it may change type) replaces a saved number.

**Thunderbird** works like Zen without the autoconfig: the colours come at its next start, light /
dark at once. Its look is all in `ostrobar.css` (`userChrome.css` only imports it), so with the theme
off Thunderbird has its own look, not a half-coloured one. `theming/thunderbird.css` sets
Thunderbird's middle layer of colours (`--layout-background-0…4`, `--layout-color-*`,
`--layout-border-*`, `--color-surface-*`, `--color-text-*`) and the few that skip it (the selection,
the folder pane and lists, the counts) to the roles; on every element, since its widgets set that
layer again on their shadow roots. It's put in each scheme's block, so a scheme without a theme yet
keeps Thunderbird's own colours. Mails are web content and keep theirs.

**Font and icons** come from the theme too, its `desktop` (in `themes/base.json`, so every theme
has it; a theme can set its own): `font` (`family`, `monospace`, `size`) for GTK (gsettings
`font-name`, `monospace-font-name`, `settings.ini`), Qt (qt6ct / qt5ct `[Fonts]`) and kitty
(`font_family`, the monospace one), and `icons` (`dark`, `light`: Papirus-Dark, Papirus-Light) for
GTK and Qt, by whether the theme is light. Hyprland's tab bar uses the bar's own `font`. The bar is
a Qt app too: with `QT_QPA_PLATFORMTHEME` it loads qt6ct, so the launcher's and the tray's app icons
come from the same icon theme.

**Without the bar** (or with an app off) each app uses its own config: kitty's
`current-theme.conf` and `hyprland.lua`'s colours, both Everforest; GTK plain adw-gtk3-dark, Qt
qt6ct's / qt5ct's own palette; starship, cava and nvim Everforest; Firefox, Zen and Thunderbird their own
look; yazi the flavor it had; Chromium the appearance it had (once it's closed); mpv,
swayimg, Snaps and hyprtoolkit their own colours.

## Your own pills

Quickshell only finds a pill's folder (as the module `qs.pills.<name>`, which its own
singletons and hot reload need) inside the bar's folder, when something in the bar imports it. So
the bar links each of yours in as `pills/<name>` and lists every pill folder there, its own and
yours, in `pillset/Imports.qml` (`elements/scripts/pillset.py`, run by `elements/Pillset.qml` at
start and every 10 s, and by the install helper). Not a fixed list: an install holds only the pills
its config uses, and a missing folder imported by name would stop the whole bar. The links and that
file aren't in git, and a link whose folder is gone is
taken away. A name the bar has already, a name it can't use, or a folder without its
`<Name>Pill.qml` shows in the ⚠ box. Edit the files in `~/.config/ostrobar/pills/<name>/`: hot
reload works through the link.

## A slim install

An install holds what it uses: the setup reflects the system it's on, as the config does. So a new
install (`install.sh` on its own) is a **sparse** git clone, fetched lazily (`--filter=blob:none`: a
file's contents come only when it's checked out): the core (`commands/ install.py CORE_DIRS`) and
the pills its layouts name. One repository, not a repository per pill: the framework, the
translations and the tests change together, and a pill never imports another.

- `pills/catalog.json` (`devtools/catalog.py`, committed, checked by a test) lists every pill, there or
  not: the installer offers them all, Settings → Pills lists the others with their packages, and the
  load check tells a pill that isn't downloaded from a name that's wrong.
- Adding one (Settings → Pills, `install.py --pills-add`): `git sparse-checkout add pills/<name>`, its
  place on a bar, its packages, its set-up; the new folder rewrites `pillset/Imports.qml` and the bar
  reloads with it.
- Taking one off is only the config. At the bar's next start (not a reload: `PersistentProperties`),
  `pillset.py --tidy` drops the folders no layout names (bar, monitors, modes); a quick undo keeps it.
  The packages the installer put there only for them (its log, `~/.local/state/ostrobar/packages.json`)
  are offered for removal once; ones you had before never are.
- An update (the bar's own offer, or `git pull` by hand: [update the bar](../how-to/update-the-bar.md))
  works as before: only the checked-out folders change.
- A full clone (a developer's, or `--full`) is never tidied.
