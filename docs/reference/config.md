# The config file

Every setting of `config.json`. How to change the bar step by step: [the how-to guides](../how-to/).
Each pill's own settings are in its README ([`pills/<name>/README.md`](../../pills/)). ⚙ → **All settings →** → **Pills** changes them too, for the pills on your bar.

## The files

| File | |
|---|---|
| `config.default.json`, in the bar's folder | the defaults, every setting explained in comments. Comes with the bar; an update replaces it. Don't edit it |
| `~/.config/ostrobar/config.json` | yours: only what you want different. Made (empty) by the installer from the start, in a folder of its own with your own `themes/` and `pills/`: keep `~/.config/ostrobar` in your dotfiles (GNU stow, a git repository) to back it up. A `config.json` in the bar's folder is used when there's none here (the installer offers to move it) |
| `~/.local/state/ostrobar/config.last-good.json` | the last version of yours that worked |
| `~/.local/state/ostrobar/config-<date>-<time>.json` | a copy from before each change the bar or the install helper made |

Both are JSON with `//` comments. A setting of yours replaces the default; an object (`look`,
`themeApps`, `wallpaper`, …) is merged key by key (`"themeApps": { "nvim": false }` changes only
nvim); `bar` and `monitors` are taken whole. Saving applies it at once.

**Changes the bar makes** touch only the entry in question: order, spacing and comments stay. Two
write more: the install helper's choice of pills writes `bar` anew, and **Reset to defaults**
empties the file. The bar writes the file in place, so a symbolic link stays one.

**What the check catches** (a ⚠ first in the right row, and a notification; [configCheck](../../pills/configCheck/README.md)):

| Problem | What the bar does |
|---|---|
| a file it can't read (a missing comma, a stray character) | keeps your config as before that edit; at start the last good version, else the defaults. A missing comma is pointed out at its line |
| a setting it doesn't know (`keyboardPeak`) | points it out; otherwise harmless |
| a setting of the wrong kind (`"keyboardPeek": "no"`) | leaves it out, uses the default |
| a theme, language or pill that isn't there, or a pill that fails to load | leaves it out; the rest works |
| two config files (yours and one in the bar's folder) | says which one is used |

## The bar's rows

| Key | | Default |
|---|---|---|
| `bar` | the rows: `{ "left": […], "center": […], "right": […] }`, each a list of boxes. Or an edge each: `{ "top": { rows }, "bottom": { rows } }`, and side bars: `"side": { "left": { "width": "compact" \| "wide", "top": […], "middle": […], "bottom": […] }, "right": { … } }`; the rows given straight go to `barEdge`. Several bars on a screen share their pills' data (one notification daemon, one capture state). On a side bar every pill stands upright, its glyph alone unless it keeps its text (`sideText`, below): kept text in rows (`compact`: a glyph or two characters a row, `wide`: a glyph and two, or four), split at spaces and separators (a time hours over minutes, a date 20 / 26 / · / 11 / · / 30, a percentage without its sign), words up to three rows, longer text leaving the glyph; cards and popups open beside it; the bar's thickness is measured from its font. A top or bottom bar has the corners where there is one; without one a side bar runs the screen's full height | see `config.default.json` |
| `barEdge` | `"top"`, `"bottom"`, `"left"` or `"right"`: where the rows given straight go (on a side: `left`, `center`, `right` as top, middle, bottom). An edge with rows of its own stays there. Also ⚙ All settings → Bar | `"top"` |
| `barWidth` | a side bar's width from `barEdge` (one under `"side"` says its own): `"compact"` or `"wide"`. Also ⚙ All settings → Bar | `"compact"` |
| `monitors` | per monitor (names: `hyprctl monitors`): its own rows, written out in full (they replace `bar` there; may hold `barEdge` and edges too); `{ "barEdge": "bottom" }` alone: `bar`'s rows on that edge; `false`: no bar | none |
| `modes` | another bar while something's going on, for every monitor: `{ "<name>": { "when": { "apps": [classes], "titles": [titles], "steam": true, "background": true }, "bar": { rows } \| false, "overlay": true, "giveWay": [ … ], "open": "command", "notifications": { "popups": [apps], "bell": [apps], "streams": [names], "critical": true } } }`. A mode is on while one of its windows (case-insensitive patterns) is on a screen, or anywhere with `"background": true` (`"steam": true`: a window of any game Steam started, by its process's `SteamGameId`, whatever its class); or by hand: `ipc call mode set <name>` / `off` / `auto`, `ipc call mode get`; or while an [automation](#automations) with its `"mode"` holds (its windows win over that). `ipc call mode toggle <name>` (a key per mode, e.g. Super+G for `game`): that mode on, it's off until its windows are gone, so the next game turns it on again; not on: to the mode's window (its `apps` before its `titles`: a game before Big Picture), or its `"open"` command started and its window shown once it's there. A mode without `"when"` is turned on and off by its key alone. While it's on, the bar is made from its rows alone: the other pills go (their memory and polling with them) and come back after; a mode without `"bar"` leaves the bar as it is (a mode for notifications alone). `"bar": false`: no bar (the volume and brightness keys still show on the screen); `"overlay": true`: over fullscreen windows too; `"giveWay"`: its own narrow-screen steps (none unless given); `"notifications"`: while it's on, only the apps in `"popups"` pop up and only those in `"bell"` show in the bell's list (patterns like `"apps"`, matched against the app's desktop entry and name; `[]`: none; left out: all), `"streams"` names the notification pill's streams that pop up (left out: all), and `"critical": true` (the default; `false` holds them too) lets critical ones through. The rest wait, a dot on the bell, and come back when the mode ends: into the bell, the newest 4 as popups, the others as "+N" on the popups' stack edge (a click opens the list). Each mode its own lists | `game`: a Steam game or Big Picture → notifications, capture, sound |
| `giveWay` | what gives way on a screen too narrow for the rows, in order, until they fit (and back once there's room; a box that had to go again right after it came back, as a window title wider in its row than in the second, comes back only once there's room for what it saved): `"shrink <pill>"` (its short form: music ▶/⏸ alone; departures without the destination; calendar without the year; system its first value; windowTitle 20 characters), `"hide <pill>"`. A pill's or a box's name. A pill that shows popups under its tab (notifications) isn't hidden. A hidden pill stays in reach: ⋯ at the inner end of its row lists them, and opens one beside the list (as All settings does its pages); its keybinds open it there too. `[]`: off | shrink those five, then hide the window title, cava, the weather … |

**A box** in a row is one of:

| Written | |
|---|---|
| `"weather"` | one pill, in a box of its own |
| `{ "lockKey": { "key": "caps" } }` | one pill with settings, in a box of its own |
| `{ "clock": ["calendar", "clock"] }` | a box (the name is a label) holding pills; each pill written as `"name"` or `{ "name": { settings } }` |

**On a box or a pill:**

| Key | |
|---|---|
| `"grow": "left"\|"right"\|"center"` | on a box: which way its cards grow. Default: right in the left row, left in the right row, away from the middle in the centre. A card that would reach past the screen's edge rests against it and grows the other way from there (its box stays where it is) |
| `"anchor": true` | on a box: in the centre row, this box sits in the screen's middle and the others chain off its sides. `{ "clock": ["calendar", "clock"], "anchor": true }`; a pill alone: `{ "clock": { "anchor": true } }`. On a pill in a box, that pill's middle is the screen's, its box around it: `{ "clock": ["calendar", { "clock": { "anchor": true } }] }`. Default: the middle box (with an even number, the gap between the two middle ones). In the centre, cards grow away from it |
| `"opensAs": "card"\|"panel"` | on a pill that opens a card: as a **card**, grown out of its box beside its tabs, or as a **panel** below the bar, on hover and on a click. Every such pill can do both. Default: the pill's own way (the launcher, calendar, phone and clock open below the bar; the mail client, All settings when clicked). A card is drawn over the other boxes of its row: they stay where they are. Also ⚙ All settings → Pills |
| `"sideText": true\|false` | on a pill, on a side bar: its text too, in rows (`true`), or its glyph alone (`false`; a pill with no glyph shows its name's first letter). Text too long for the bar's width leaves the glyph. Default: on for the clock, weather, departures and workspaces, off for the rest. Also ⚙ All settings → Pills, with a side bar |
| `"yields": true` | on a pill: it steps aside while another box in its row is pinned open |

The centre's anchor box (the middle one unless one has `"anchor": true`) is centred on the screen. When the left or right row reaches into the
centre (a long window title), the centre moves aside, one gap from it, and back when there's room.

## Background services

`services` lists pills added as **background services only**: what they give the bar, other pills and
you goes on, with no pill on the bar. Each is written like in a row: `"weather"`, or
`{ "weather": { "provider": "metno" } }` with its settings. Default `[]`. A pill on the bar gives them
anyway. Also ⚙ All settings → Pills ("Background services" on a pill, "Add only background services"
under More pills), the install helper's first step, and `install.sh --services-add <pill>` /
`--services-off <pill>`. A background service works only when something asks or when it's time: nothing
is shown, nothing polls for a view. What the pill opens itself (the map showing a place, departures'
"Plan a trip") is offered only while the pill is on a bar.

| Pill | Its background services |
|---|---|
| `atlas` | when to leave on foot, by bike or by car to be at an event in time |
| `battery` | a notification when the battery runs low |
| `brightness` | the screen's brightness by key, its level shown on the screen |
| `calendar` | events sent to it (Send to → Calendar) go into your calendar, and the automations can hold during your events |
| `capture` | screenshots, recordings and replays by key (`ipc call capture …`) |
| `clock` | alarms: an event sent to Alarm, or `ipc call alarm add 07:30`; they ring with a notification |
| `departures` | when to leave by public transport to be at an event in time |
| `mail` | new mail as notifications; their open and send to → mail go to your mail client (its client setting) |
| `notification` | notifications pop up in the corner of the screen (or each stream in its place); do not disturb keeps them quiet. The list of past ones needs the bell |
| `phone` | things sent to your phone (Send to → Phone), and a ringing alarm on it |
| `sound` | the volume shown on the screen when it changes |
| `weather` | the weather for the automations (one by rain or snow), fetched only when they ask |

A pill named there that has none, or isn't there, is left out and shown in the ⚠.

What pills can do for each other, the automations and you (their extras) is opt-in: `"extras"` (default
`{}`) turns each on by name, `{ "weather.now": true }`. Each one, in words: [extras.md](extras.md).

## The look

| Key | | Default |
|---|---|---|
| `theme` | `<scheme>/<variant>` (below). ⚙ or `ipc call theme set …` switch for now; changing this line switches again | `"everforest/dark"` |
| `language` | a file in `languages/`: `"en"`, `"sv"`. Like the theme | `"en"` |
| `look` | sizes over the theme's, for every theme: `"animation"` (ms), `"radius"`, `"cardRadius"`, `"boxGap"`, `"panelGap"` and [the other sizes](theme-files.md#sizes) (px); `"opacity"`: the boxes' and cards' background, 30–100 (%); `"scale"`: the whole bar bigger or smaller, 75–200 (%). All settings → Layout writes them | `{}` |
| `fonts` | `{ "bar", "desktop", "monospace" }` by family name (`fc-list : family`); `""` = the theme's. `bar` must be a Nerd Font (the icons are its glyphs); `desktop` and `monospace` go to the apps that follow the theme. Also ⚙ All settings → Theme → Fonts | all `""` |
| `reload` | what changed files (an update, your edit) do to the running bar: `"restart"` starts it again a moment later (always loads cleanly); `"hot"` (for developing pills) reloads it in place, quicker, open cards stay open. `OSTROBAR_RELOAD=hot` in the bar's environment wins | `"restart"` |
| `checkUpdates` | `true`: about two minutes after the bar starts and then every 12 hours, it asks the repository it came from (a `git fetch`) for a newer version of itself and offers it in a notification with Update: a fast-forward, then a restart ([how-to](../how-to/update-the-bar.md)). Never over changes or commits of your own in its folder. `false`: never asks. `OSTROBAR_CHECK_UPDATES=0` / `1` in the bar's environment wins | `true` |
| `logRestarts` | for developing the bar: `true` logs every start and restart of the bar and why, and a bar that stopped with no restart (a crash, with its signal); `devtools/restarts.sh` shows the log (`~/.local/state/ostrobar/restarts.log`, the last 500). `OSTROBAR_LOG_RESTARTS=1` in the bar's environment wins | `false` |
| `watchCommits` | for developing the bar: `true` restarts it when its folder's git commit changes (a merge or checkout; Quickshell can miss the files git writes). Reads `.git` every 5 s, so off unless needed. `OSTROBAR_WATCH_COMMITS=1` in the bar's environment wins | `false` |
| `keyboardPeek` | `true`: moving with the keyboard ([Super+B](keys.md#the-bar-superb)) opens each pill's card; `false`: a ring shows where you are | `true` |
| `loginScreen` | the login screen in the bar's look (themeApps `sddm`): `{ "welcome": "Hi!" }` over its card; left out, "Welcome, buddy!" in the bar's language; `""` none | `{}` |
| `cursorColor` | the cursor's body (themeApps `cursor`): a colour of the theme by name (`"accent"`, `"orange"`, `"red"` … as in [theme files](theme-files.md)) or `"#rrggbb"`; `""`: the theme's (its `cursor`, else the accent) | `""` |
| `cursorOutline` | the cursor's outline (themeApps `cursor`): the same kinds as `cursorColor`; `"bg"` (a dark edge in a dark theme) or `"#000000"` makes a bright cursor stand out on light windows too; `""`: the theme's (else the text colour) | `""` |
| `cursorTheme` | an installed cursor theme (themeApps `cursor`), used as it is instead of the theme's coloured one: `"Bibata-Modern-Ice"`; ⚙ → Theme lists them. `""`: the theme's | `""` |
| `hoverPeek` | `true`: resting the pointer on a pill opens its card for a look; `false`: cards open only on a click | `true` |
| `contrast` | `"readable"`: every text colour under WCAG AA (4.5:1) on the bar's surfaces is made darker (light themes) or lighter (dark ones) until it reads, keeping its hue; `"theme"`: the theme's own. All settings → Theme → Contrast; `devtools/contrast.py --readable` shows the result per theme | `"theme"` |
| `reduceMotion` | `true`: no animation (cards and panels open and close at once) and nothing that moves by itself: no blinking or breathing (the signs stay), no scrolling titles, no audio bars (the cava pill hides). All settings → Layout → Motion → Mode | `false` |
| `captures` | what screenshots, recordings and screen sharing leave out: `"noBar"` (the bar with its cards) and `"noNotifications"`; `true` leaves it out. `"countIn"`: seconds (0–60) of a big countdown in the middle of the screen before a screen recording starts, after the area is drawn or the screen picked; 0 is none (the capture card's and All settings' chips: none, 3, 5, 10) (Hyprland's layer rule `no_screen_share`, set again after each Hyprland reload). Hyprland paints a left-out layer black; with the capture plugin (`./install.sh --capture`: built for your Hyprland, loaded from `hyprland.lua`, built again by the bar after a Hyprland update), what's under it shows; without it the ⚠ says so. All settings → Captures, and the capture card. Only while the two differ do the notifications get a layer window of their own (`ostrobar-popups`). Each notification stream away from the bell has its own (`ostrobar-popups-<stream>`) and can say for itself: the notification pill's `"streams"` | `{ "noBar": false, "noNotifications": false, "countIn": 0 }` |
| `keyboardVim` | `true`: h / j / k / l move as ← / ↓ / ↑ / → too, on the bar and in the cards (not while typing in a field). On the bar they're your keys file's ([keys](keys.md#your-keys-file)): this picks its preset the first time; ⚙'s Vim keys changes both | `false` |
| `keyboardStart` | where Super+B starts: `"last"` (the pill you left off on; the first time, the middle one), `"left"`, `"center"`, `"right"`, or a pill's name (`"launcher"`) | `"last"` |

**Themes** (`theme`):

| Scheme | Variants |
|---|---|
| `everforest` | `dark`, `light` |
| `gruvbox` | `dark`, `light` |
| `catppuccin` | `latte` (light), `frappe`, `macchiato`, `mocha` |
| `tokyonight` | `night`, `storm`, `moon`, `day` (light) |
| `highcontrast` | `dark`, `light`: every text colour at least 7:1 (WCAG AAA) |
| `rosepine` | `main`, `moon`, `dawn` (light) |
| `nord` | `dark` |
| `dracula` | `dark` |

## Dates and times

How times and dates read on every pill. `""` follows the language (its locale).

| `dateTime` | | Default |
|---|---|---|
| `clock` | `"24h"` or `"12h"` | `""`: the language's |
| `date` | `"iso"` (2026-11-25), `"dmy"` (25/11/2026), `"mdy"` (11/25/2026), `"dots"` (25.11.2026), `"long"` (25 Nov 2026), `"language"` (its short date), or a pattern of your own (`"ddd d MMM yyyy"`: [Qt's date format](https://doc.qt.io/qt-6/qml-qtqml-qt.html#formatDateTime-method)) | `""`: `"iso"` |
| `weekStart` | `"monday"`, `"sunday"` or `"saturday"` | `""`: the language's |
| `weekNumbers` | `true`: week numbers in the calendar. A week starting on Monday: ISO 8601; another day: week 1 holds 1 January | `true` |

**One pill its own**, like a pill's own look over the theme: `"dateTime"` in its settings, with
only what's different; the rest comes from here.

```jsonc
{ "clock": { "dateTime": { "clock": "12h" } } }
```

## Units

| `units` | | Default |
|---|---|---|
| `temperature` | `"celsius"` or `"fahrenheit"`: the weather, the system's temperatures | `""`: the language's region (US English: Fahrenheit) |

One pill its own, as with dates: `{ "weather": { "units": { "temperature": "fahrenheit" } } }`.
Wind speeds stay in m/s.

## The desktop

| Key | | Default |
|---|---|---|
| `themeApps` | which apps follow the theme: `{ "<app>": true\|false }`; one not listed follows, except `cursor` (opt-in: `"cursor": true`; the install helper ticks it). The apps and what each needs: [theme-apps.md](theme-apps.md) | all `true`, `cursor` `false` |
| `wallpaper` | `{ "pictures": { "<key>": "<file or folder>" } }`, a key being a theme (`"everforest/dark"`), a scheme (`"gruvbox"`), `"light"` / `"dark"`, or `"default"` (everything else, and when `themeApps.wallpaper` is off). A folder: one of its pictures per theme. Nothing that fits: the theme's own picture (its file's `wallpaper`), else a gradient in the theme's colours. A picture sent to Share's **Wallpaper** (Snaps' Send To…) is put here, for the theme on now | `{ "pictures": {} }` |
| `location` | the bar's place, `{ "name", "lat", "lon" }`: the weather and the automations' sunrise and sunset. Kept in the keyring when there is one: then it says `"keyring"` here ([privacy](privacy.md)). `"home"`: your home is the bar's place too, for a computer that stays put (⚙ → Privacy → The bar's place; one place in the keyring, not two) | Stockholm |
| `home` | your home, `{ "name", "lat", "lon" }`: the map starts there when it can't tell where you are, the calendar's "leave home at …" too. ⌂ beside a place's name on the map sets it. Kept in the keyring like `location` | none |
| `roundHome` | (⚙ → Privacy) `true`: your home is sent to services (routes, place search) only as the middle of its 200 m square; other places as they are ([privacy](privacy.md#your-home-rounded)) | `false` |

## Automations

`automations` is a list; each automation holds while its conditions do, and sets something then.

| Condition | |
|---|---|
| `from`, `to` | `"HH:MM"`, `"sunrise"` or `"sunset"`, with an offset in hours and minutes (`"sunset-00:30"`, `"sunrise+01:15"`; `"-30m"` / `"+1h"` read too); sun times at `location`. `to` before `from` runs over midnight. ⚙ picks them from drop-downs: All day or Part of the day, then Starts and Ends: a time, or sunrise / sunset, before or after by hh:mm |
| `repeat` | which days, as a calendar's recurring event (without it: every day). `"every"`: `"day"`, `"week"`, `"month"` or `"year"`; `"interval"`: 2 is every other; `"days"`: a week's (`["mon", "fri"]`) or a month's dates (`[1, 15]`), else the start's; `"between"`: a year's from one day to another, every year (`["12-01", "02-28"]`: every winter); `"start"` / `"until"`: `"YYYY-MM-DD"`, the first and last day. A time over midnight belongs to the day it starts: `{ "from": "17:00", "to": "23:00", "repeat": { "every": "week", "days": ["fri"] }, "dnd": true }` |
| `weather` | `"clear"`, `"partly"`, `"cloudy"`, `"fog"`, `"rain"`, `"sleet"`, `"snow"`, `"thunder"`, or a list (Share's `weather` question: the weather pill on the bar, or as a [background service](#background-services); without it, never) |
| `temperature` | in °C, now: `{ "below": 0 }`, `{ "above": 25 }`, or both (between); from the same `weather` answer, so without it never |
| `forecast`, `within` | the same words as `weather`: it's that weather now, or the forecast says it within the next `within` hours (1–12, default 3): `{ "forecast": "rain", "within": 2, "wallpaper": "~/Pictures/rain/" }` |
| `event` | `true`: while an event with a time is on in your calendar; or words, `"meeting"` or a list, found in an event's title or naming its calendar (`"Work"`): an all-day event counts too. The calendar pill answers, on the bar or as a background service; an event added counts within 15 minutes |
| `app` | while a window of the app is open, on any workspace: its window class (`hyprctl clients`) as a case-insensitive pattern, or a list (`"steam"`, `["^steam_app_", "gamescope"]`). Opened again later: the automation starts again |

Without `from` / `to`, an automation holds all day while its other conditions do; with `event`, while the
event is on: `{ "event": "meeting", "dnd": true }` is do not disturb in your meetings.

| Sets | |
|---|---|
| `variant` | `"light"` or `"dark"` of the current scheme |
| `theme` | a whole theme |
| `dnd` | `true`: do not disturb, off again when the automation ends |
| `nightLight` | a warmer screen, in kelvin (`3500`; `true` = 4000); needs hyprsunset running |
| `wallpaper` | a picture or a folder, before `wallpaper.pictures` |
| `mode` | a bar mode from `modes` while the automation holds: `{ "from": "09:00", "to": "17:00", "mode": "work" }`. A mode's own windows win over it (a game during work); one set by hand (its key, `ipc call mode set`) holds until the next automation with a mode starts or ends |
| `launch` | a command (as in a terminal, `sh -c`), started when the automation starts: once, not again when the bar restarts. Unlike the others, every automation that holds starts its own. It runs as a user systemd unit, `ostrobar-automation-<n>-…` |
| `close` | with `launch`: `true` stops what it started when the automation ends, or the automations are turned off: `{ "app": "steam", "launch": "discord", "close": true }`. An app that hands its window to one already running (a browser) leaves nothing to stop |
| `set` | what other pills take through Share, while the automation holds: `{ "brightness": 30, "map-scheme": "dark" }`. `brightness`: the screen's, 1–100 (the brightness pill); `map-scheme`: `"auto"`, `"light"` or `"dark"` (the map). Each goes back to what it was when the automation ends. Nothing happens while no pill takes it, on the bar or as a [background service](#background-services) |

For each setting, the first automation that sets it and holds wins (`launch`: each its own). A change by hand (⚙, the bell, a
command) holds until the next automation starts or ends.

| Key | | Default |
|---|---|---|
| `automations` | the list above | `[]` (two example sets, commented out, in `config.default.json`) |
| `automationsOn` | `false`: the automations are off, kept. ⚙'s "Follow the automations" | `true` |
| `nightLightExceptions` | when the night light pauses: `{ "apps": [window classes, regular expressions], "fullscreen": true }` | image and video editors, players, games, full screen |
