# ostrobar

<p align="center"><img src="docs/images/logo/ostrobar.svg" alt="ostrobar" width="280"></p>

![The bar: workspaces, a track playing, the date and time, messages, the next departure, the weather, sound, lock keys and the system](docs/images/bar.png)

ostrobar is a bar for Hyprland, built with [Quickshell](https://quickshell.org). It's made of small
standalone widgets called **pills**: a pill for the forecast, a launcher of its own, a music
player, a departure board for public transport, and many more. Pills can be combined in
**PillBoxes**, either to group them together or to make one solid bar. The bar has theming
support, both for the bar itself and for individual pills, if you want them in colours of their
own: you could make a rainbow. The theming also reaches the rest of your desktop: GTK and Qt apps,
the terminal, window borders, browsers (Firefox, Zen, LibreWolf, Floorp, Waterfox, Chromium, Chrome, Brave, Edge, qutebrowser), Thunderbird, the lock screen and the
wallpaper.

Pills can do a lot more than show something: add events straight in the calendar, read and write
mail in a full mail client, plan a trip on the departure board. Hover a pill to peek at more, and
click it to pin the card open or to expand it into a bigger view. Sort them into the left, centre
or right of the bar. Missing a pill? [Make your own](docs/how-to/make-a-pill.md)!

<p>
  <img src="docs/images/music.png" alt="The music pill's card: cover, title, artist, play controls and progress" width="49%">
</p>
<p>
  <img src="docs/images/calendar.png" alt="The calendar card: the month with week numbers" width="40%">
  <img src="docs/images/system.png" alt="The system card: CPU and RAM graphs and the top processes" width="42%">
</p>

*Hovering a pill: the music playing, the calendar and the system.*

### Wherever you are

The departure board shows your stop, and the forecast the bar's place (`location` in
`config.json`); the pills' setups find both by name. Departures come from SL in Stockholm,
transport.opendata.ch for all of Switzerland, Entur for Norway and Transitous for many more
countries. The forecast comes from SMHI, Open-Meteo, MET Norway, DWD (Bright Sky) or
FMI: the weather pill's setup suggests one made for your country if available, and Open-Meteo covers
everywhere else.

The bar and its installer come in English, Swedish, Norwegian, Danish, Finnish, Icelandic, German,
French, Spanish, Italian, Portuguese, Romanian, Polish and Japanese. **The translations other than
Swedish haven't been reviewed by native speakers yet**: expect odd wording here and there, and
corrections are welcome ([add or fix a language](docs/how-to/add-a-language.md)).

<table>
  <tr><th>Zürich</th><th>Genève</th></tr>
  <tr>
    <td><img src="docs/images/cities/zurich-departures.png" alt="Departures from Zürich HB"><br>
        <img src="docs/images/cities/zurich-weather.png" alt="The forecast for Zürich, from Open-Meteo"></td>
    <td><img src="docs/images/cities/geneve-departures.png" alt="Departures from Genève"><br>
        <img src="docs/images/cities/geneve-weather.png" alt="The forecast for Genève, from Open-Meteo"></td>
  </tr>
  <tr><th>Bern</th><th>Stockholm</th></tr>
  <tr>
    <td><img src="docs/images/cities/bern-departures.png" alt="Departures from Bern"><br>
        <img src="docs/images/cities/bern-weather.png" alt="The forecast for Bern, from Open-Meteo"></td>
    <td><img src="docs/images/cities/stockholm-departures.png" alt="Departures from T-Centralen in Stockholm, with a notice from SL"><br>
        <img src="docs/images/cities/stockholm-weather.png" alt="The forecast for Stockholm, from SMHI"></td>
  </tr>
</table>

### Themes

Eight theme families are included, most with light and dark variants. A theme colours the whole bar
and, if you like, the rest of the desktop with it: here the bar's three rows, with the desktop
between them cut out.

**Everforest dark**, the default: soft greens on a warm grey-green.
![The bar in Everforest dark](docs/images/themes/everforest-dark.png)

**Catppuccin Mocha**: pastel colours on a deep blue-grey.
![The bar in Catppuccin Mocha](docs/images/themes/catppuccin-mocha.png)

**Gruvbox dark**: warm, retro yellows and oranges on brown-black.
![The bar in Gruvbox dark](docs/images/themes/gruvbox-dark.png)

**Nord**: cool arctic blues.
![The bar in Nord](docs/images/themes/nord-dark.png)

**Tokyo Night**: neon accents on a dark night blue.
![The bar in Tokyo Night](docs/images/themes/tokyonight-night.png)

**Dracula**: purple and pink on dark grey.
![The bar in Dracula](docs/images/themes/dracula-dark.png)

**Rosé Pine Dawn**, a light one: muted rose and pine on warm paper.
![The bar in Rosé Pine Dawn](docs/images/themes/rosepine-dawn.png)

**Catppuccin Latte**, light: the pastels on a pale background.
![The bar in Catppuccin Latte](docs/images/themes/catppuccin-latte.png)

**High contrast**, dark and light: every text colour at least 7:1 (WCAG AAA). Any other theme can
be made readable too (WCAG AA): ⚙ → All settings → Theme → Contrast.

The ⚙ pill switches between them, and they can change by themselves: light by day and dark by night
([automations](docs/how-to/automations.md)).

## What's on the bar?

Pills!

The bar has three sections: **left**, **centre** and **right**. Each section is a row of boxes, and
each box holds one or more pills. A pill alone gets a box of its own; pills in the same box share
one rounded box, and when one of them opens a card, the others become tabs along its top. What goes
where is your `config.json` in `~/.config/ostrobar/`, which holds only what you change from the
defaults in `config.default.json` ([every setting](docs/reference/config.md)).

### All the pills

| Pill | What it does |
|---|---|
| [`battery`](pills/battery/README.md) | a laptop's battery: the level, the time left, the power profile; a warning when it's low |
| [`bluetooth`](pills/bluetooth/README.md) | Bluetooth devices: connect, disconnect, their battery |
| [`brightness`](pills/brightness/README.md) | a laptop's screen brightness and keyboard light; the level on the bar when a key changes it |
| [`calendar`](pills/calendar/README.md) | the date; the month on hover; a calendar with a day or week agenda, where you add events |
| [`capture`](pills/capture/README.md) | screenshots (an area, a window, the screen) and screen recordings |
| [`cava`](pills/cava/README.md) | audio bars while music plays |
| [`clock`](pills/clock/README.md) | the time; a timer and alarms |
| [`departures`](pills/departures/README.md) | a departure board and trip planner for your stop; from SL (Stockholm), Switzerland, Norway (Entur) or many more countries (Transitous) |
| [`launcher`](pills/launcher/README.md) | apps, maths, websites, web search, emoji and symbols, clipboard history |
| [`lockKey`](pills/lockKey/README.md) | Num Lock or Caps Lock |
| [`mail`](pills/mail/README.md) | unread mail, and a full mail client |
| [`music`](pills/music/README.md) | the playing track; a player with cover, queue and playlists |
| [`musicClient`](pills/musicClient/README.md) | shows or hides your music client |
| [`network`](pills/network/README.md) | online, limited or offline |
| [`notification`](pills/notification/README.md) | notifications: the bell, the history, popups, do not disturb |
| [`phone`](pills/phone/README.md) | your phone through KDE Connect: battery, ring it, send files, SMS |
| [`power`](pills/power/README.md) | lock, suspend, hibernate, reboot, shut down |
| [`settings`](pills/settings/README.md) | ⚙: the theme in a card, and All settings: look, bar, language, dates, units, each pill's settings, the apps in the theme, rules, wallpaper; saved in `config.json` |
| [`signal`](pills/signal/README.md) | shows or hides Signal, with the unread count |
| [`sound`](pills/sound/README.md) | volume, outputs, the microphone, the apps playing sound |
| [`submap`](pills/submap/README.md) | the active Hyprland submap |
| [`system`](pills/system/README.md) | CPU and RAM; graphs, temperatures, the GPU, the top processes |
| [`tray`](pills/tray/README.md) | the apps' tray icons |
| [`updates`](pills/updates/README.md) | pending package updates, and a button to run them |
| [`weather`](pills/weather/README.md) | the weather now, the next 12 hours and 7 days, from a service that needs no key |
| [`windowTitle`](pills/windowTitle/README.md) | the focused window's title |
| [`workspaces`](pills/workspaces/README.md) | Hyprland's workspaces |

Each pill's README has its settings, keys and commands.

Layouts to start from (minimal, one solid bar, a second monitor, the bottom edge):
[change what's on the bar](docs/how-to/change-the-bar.md).

## Requirements

- Arch Linux (or one based on it, with pacman)
- Hyprland 0.57 or later (the Lua config, `hyprland.lua`)
- Quickshell 0.3.2 or later
- Python 3, and an AUR helper (yay or paru)

Each pill needs a few packages of its own; the installer installs them. All of them, pill by
pill: [requirements](docs/reference/requirements.md). What it costs in memory and CPU:
[resources](docs/reference/resources.md).

## Installing

```sh
sudo pacman -Syu --needed git          # the system up to date, and git
git clone <the repository> ~/.config/quickshell/ostrobar
cd ~/.config/quickshell/ostrobar
./install.sh
```

Or only the installer, which fetches the rest itself (git too, if it's missing):

```sh
curl -fsSL https://ostropunk.github.io/ostrobar/install.sh | bash
```

[Install with only the installer](docs/how-to/install-with-only-the-installer.md): what it does, and
how to read it first.

That install is **slim**: it holds the core and only the pills you use, fetching each one when you
choose it (⚙ All settings → Pills → Add, or `ostrobar --pills-add <pill>`) and dropping one no bar names
any more at the next start. The docs and the developer's files come with `--docs` / `--dev`;
`./install.sh --full` (or `git sparse-checkout disable`) gives you the whole tree, and `--slim` makes a
full clone slim. A `git clone` like the one above is full.

The installer checks the base and explains anything missing, then asks which pills you want, which
apps follow the theme, the theme and the language; it installs the packages, sets up the pills
that need an account, and offers keybinds and starting the bar at login. It asks before every
change and backs up what it touches: `--dry-run` only shows, `--undo` takes it back.

New to it? [Getting started](docs/tutorials/getting-started.md) walks you through the install and
your first changes.

## Documentation

- [Tutorials](docs/tutorials/): getting started, your first pill (in QML or in Python).
- [How-to guides](docs/how-to/): set up mail, the calendar, the departure board; change the bar,
  the theme, the automations; put your apps in the theme; make a theme, a pill, a language.
- [Reference](docs/reference/): every setting, command and key; the pills (each one's README in
  [`pills/`](pills/)); requirements, the framework, the theme files, memory and CPU.
- [Explanation](docs/explanation/): the concepts, and how it works inside.
- [Developing ostrobar](docs/developing.md): the project's rules, where things are, pitfalls,
  testing.
- [Privacy](docs/reference/privacy.md): what the bar keeps on your computer, what it sends to which
  service, and how to delete it. No account, server or analytics of its own.
- [Contributing](CONTRIBUTING.md): reporting a bug (`commands/report.py`), sending a pill of your own.

## Licence

MIT ([LICENSE](LICENSE)). The themes' colour palettes come from their projects, under their own
licences: [THIRD-PARTY.md](THIRD-PARTY.md).
