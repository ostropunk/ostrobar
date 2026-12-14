# Privacy

What ostrobar keeps, where, and what it sends to whom. Written along the lines of the EU's General
Data Protection Regulation (GDPR): what is processed, why, by whom, for how long, and how you see,
change or delete it. It describes what the software does; it isn't legal advice.

## In short

- ostrobar runs on your computer and keeps what it knows there. There is no ostrobar account,
  server, analytics or crash reporting. The people who make ostrobar receive nothing from it.
- Some features ask a service on the internet: a map, a forecast, a timetable. They run only when
  you put that pill on your bar or use that feature. They send the service what the answer needs,
  usually a place, and nothing else.
- Under the GDPR, keeping your own data on your own computer is your own business. When the bar
  asks a service for you, that service receives the request and its own privacy policy covers what
  it does with it. You choose which services the bar uses.
- Your places (the bar's place, your home) are kept encrypted in the system keyring when you have
  one. With `"roundHome": true` (⚙ → Privacy), your home is only sent to about 200 m. A computer that
  stays put can have your home as the bar's place (⚙ → Privacy → The bar's place, `"location": "home"`):
  one place kept, and read from the keyring once at start, not twice.
- ⚙ → Privacy → **Forget everything** deletes what the bar keeps about you in one go.

## What stays on your computer

| What | Where | Holds | Deleted |
|---|---|---|---|
| Your settings | `~/.config/ostrobar/config.json` | the pills you use, their settings, the theme | by you |
| Your places | the keyring (service `ostrobar-place`), else in `config.json` | the bar's place, your home | `secret-tool clear service ostrobar-place account home` (or `location`); `ipc call location clearHome` |
| Mail passwords | the keyring (service `ostrobar-mail`) | one per account | the mail pill's setup, or `secret-tool clear` |
| MET Norway contact | the keyring (service `ostrobar-weather`), else in `config.json` | the contact you gave the weather setup | the weather setup (an empty contact) |
| The bar's state | `~/.local/state/quickshell/…/ostrobar` and `~/.local/state/ostrobar/` | alarms, automations applied, notification history, the departures you sent on, recent trips | delete the folder |
| Caches | `~/.cache/ostrobar/`, `~/.cache/ostrobar-mail` | places looked up, update checks, wallpapers, mail headers | any time: the bar fetches them again |
| Themes' pictures | `~/.local/share/ostrobar/wallpapers/` | the wallpapers themes name, downloaded once | any time: downloaded again when the theme is used |
| The restart log | `~/.local/state/ostrobar/restarts.log` | when the bar restarted and why (only with config `"logRestarts"`) | delete it |

The keyring is unlocked when you log in with your password. With automatic login it stays locked:
the bar then asks you to unlock it once per login, when it reads your places. Cancelled, the bar
uses Stockholm as its place until the next start; a place it couldn't put away stays in
`config.json` as text, and a notification says so.

Nothing here leaves the computer unless you copy it somewhere yourself. If you keep `config.json`
in a dotfiles repository, keep that repository private: the keyring keeps your places out of it.

## What is sent, and to whom

Every request carries your computer's IP address, as every internet connection does, and the name
`ostrobar` as its program (the HTTP User-Agent). Nothing else is added: no account, no device
identifier, no tracking cookie.

### Places, maps and routes (the map pill, the calendar's leave in time)

| Service | Run by | Receives | When |
|---|---|---|---|
| tile.openstreetmap.org | OpenStreetMap Foundation | which map squares you look at | while the map is on screen |
| tiles.openfreemap.org | OpenFreeMap | which map squares you look at, the map's style (once a week), its fonts and symbols | while the map is on screen, in the theme's colours (MapLibre installed) |
| tile.opentopomap.org | OpenTopoMap | which map squares you look at | while the map shows the Terrain layer |
| a.tile-cyclosm.openstreetmap.fr | OpenStreetMap France (CyclOSM) | which map squares you look at | while the map shows the Cycling layer |
| tile.memomaps.de | memomaps.de (ÖPNVKarte) | which map squares you look at | while the map shows the Public transport layer |
| a.tile.openstreetmap.fr | OpenStreetMap France (HOT) | which map squares you look at | while the map shows the Humanitarian layer |
| photon.komoot.io | komoot | what you type in the search, and the map's centre to sort results | while you search; an event's place when you open the event |
| nominatim.openstreetmap.org | OpenStreetMap Foundation | a place you right-click, or a search | when you ask |
| valhalla1.openstreetmap.de | FOSSGIS e.V. | a route's start and end | a route by car, bike or on foot |
| api.transitous.org | Transitous | a route's start and end, and the time | a route by public transport |

A route starts where you are: geoclue's answer, else your home, else the bar's place. The map's
links (www.openstreetmap.org, transitous.org, nominatim.org, and the layers' credits: openfreemap.org, www.openmaptiles.org, opentopomap.org,
www.cyclosm.org, www.openstreetmap.fr, memomaps.de, www.hotosm.org) open in your browser only when you
click them.

### Weather (the weather pill)

The forecast service you chose receives the bar's place: SMHI
(opendata-download-metfcst.smhi.se), MET Norway (api.met.no, with the contact you gave, if any),
Open-Meteo (api.open-meteo.com), Bright Sky for DWD (api.brightsky.dev) or FMI (opendata.fmi.fi).
Forecasts are kept in the cache for a while, named by their place.
The weather setup sends the place name you type to Open-Meteo's place search
(geocoding-api.open-meteo.com).

### Departures (the departures pill)

The provider you chose receives the stops you look at and the trips you plan, with their places:
SL (transport.integration.sl.se, journeyplanner.integration.sl.se; credit to www.trafiklab.se),
Entur (api.entur.io; its licence on data.norge.no), Swiss public transport (transport.opendata.ch,
opentransportdata.swiss) or Transitous (api.transitous.org).

### Themes

A theme can name its own wallpaper (its file's `"wallpaper"`: an `https://` address). The first time the
theme is used, the site that address points to receives a request for that picture; it's kept after
that, and asked for again only if the theme names another picture.

### Your own accounts

- **Mail and calendar**: the servers you set up (your own, or e.g. posteo.de, dav.mailbox.org,
  caldav.icloud.com, caldav.fastmail.com) receive your login, as any mail or calendar program does.
- **Phone**: KDE Connect talks to your phone over your own network.
- **Where am I**: geoclue, the system's location service, may ask a Wi-Fi location service; which
  one is geoclue's setting (`/etc/geoclue/geoclue.conf`), not the bar's.

### Updates and the installer

- **Bar updates** fetch from the repository the bar was installed from (github.com).
- **Package updates** (the updates pill) ask your distribution's mirrors and, with an AUR helper,
  aur.archlinux.org: the same as running the update check yourself.
- **The installer** comes from ostropunk.github.io or github.com, and may fetch an AUR helper from
  aur.archlinux.org.
- **The launcher**'s web search opens your browser on duckduckgo.com (or the search you set):
  the browser sends that, not the bar.

## Your home, rounded

With `"roundHome": true` in `config.json`, every place the bar sends that is within about 50 m of
your home is sent as the middle of the 200 m square your home is in. Always the same square, so
asking again doesn't give a new guess around the house. Routes from home then start up to 200 m
away. Other places, the bar's place included, are sent as they are.

## Your rights, in practice

- **See**: everything is in the files and keyring items above, in plain JSON, apart from what the
  keyring encrypts (`secret-tool lookup service ostrobar-place account home` shows it).
- **Change or delete**: ⚙ → Privacy → Forget everything deletes your places, the histories the
  pills keep (notifications, launches, copied characters, recent trips, addresses learned from
  mail), the caches with places in them and `config.json`'s older copies. Your settings, alarms,
  accounts and passwords stay; each pill's setup removes those. You can also edit or delete the
  files above yourself; take pills off the bar to stop their requests.
- **The services**: what a service keeps of a request (its logs, for how long) is set by its own
  privacy policy. Ask that service; the bar can't delete anything there.

## For contributors

A new feature that sends something out names its service on this page, in the same change.
`tests/privacy_test.py` fails when the code contacts a server this page doesn't name, or sends a
place without going through `Location.outward` (the rounding).
