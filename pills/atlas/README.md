# atlas

A map of OpenStreetMap, in a card or over the whole screen: places searched as you type, routes by car, bike, on foot and by public transport, and places sent on to your phone, the browser or other pills, or shown when they're shared with you.

## Using it

- **Hover**: a small map of the place you chose (or the bar's place), with the route's time and distance if there is one, and a search field: start typing and the map opens, searching for what you typed.
- **Click**: the map in a panel under the bar; **F11** / **z** or its button: over the whole screen, as the mail client. Type in the search field: places as you type; Enter or a click picks one.
- **With the keyboard** (the bar's keyboard navigation, and a screen reader): into the card, you're on the place's name; Shift+Tab to the search, Tab through the results (one stop each, read with their address), Enter picks one and you're on its name. The map is a stop of its own: the arrows move it, Page Up / Page Down (or + / −) zoom, Home goes back to the place; Tab on.
- **Layers**: the chips above the map draw it another way: **Standard** (OpenStreetMap's own), **Terrain** (OpenTopoMap: heights and paths), **Cycling** (CyclOSM: cycle ways and their kind), **Public transport** (ÖPNVKarte: lines and stops) and **Humanitarian** (HOT: clear, for finding your way). The one you choose stays while the bar runs; the setting `"layers"` says which chips there are. There are no aerial photos: none are free to use.
- **Right click** on the map: what's there.
- **A place**: its name and address, a route there by car, bike, on foot or by public transport (from where you are, as **Start over** finds it, or a place you chose with **Start here**; ✕ goes back to where you are), and **Send to** (your phone, the browser, the clipboard, any pill that takes places). ⌂ beside its name makes it your home (config `"home"`, for the whole bar: departures' trips home, the calendar's leave in time); lit, it is your home.
- **Shared with you**: a place another pill or a program sends (`ostrobar share send geo "geo:59.33,18.07"`) opens the map on it. With its set-up (`python3 pills/atlas/scripts/setup.py`, which the installer offers), the map is the computer's handler for `geo:` links, so a place opened anywhere lands here: a link in a browser or a mail, and what your phone shares through KDE Connect. `--undo` gives them back to the one before.
- **A trip shared with you** (GPX, `application/gpx+xml`: a journey from the departures pill's map button) shows as the route: its lines on the map, its legs with their times beside it.
- **When to leave**: other pills may ask the map when to leave home to be somewhere in time (the calendar's leave in time: Share's `leave-by` question). It answers for the ways asked (on foot, by bike, by car, by public transport) with `elements/scripts/routes.py`, arriving by the time asked; your home is rounded first when `roundHome` is on.
- **Start over** (the crosshair): no place, no route, the map on where you are. geoclue, the system's location service, finds you from the Wi-Fi networks around; the set-up allows the bar in its config (with sudo, shown first). Without Wi-Fi (a desktop), without geoclue or not allowed: your home (⌂, config `"home"`), else the bar's own place (config `"location"`). With the setting `"locate": "home"` it's your home always, and geoclue isn't asked.
- **It remembers**: the map opens where you left it, while the bar runs. Something new (a place, a route, a trip) opens it on that instead; a route or trip is shown whole, with a margin, in the card and in the hover map.
- **In the theme's colours**: the Standard layer is drawn from vector tiles (OpenFreeMap's, of OpenStreetMap's data) in the theme's own colours: water towards its blue, woods and parks towards its green, big roads in its orange and yellow, labels in its text colours. Another theme repaints it. It needs MapLibre (the package `maplibre-native-qt`, which the pill's packages include); without it, or with `"themed": false`, the Standard layer is OpenStreetMap's own tiles, darkened for a dark map. The other layers are always their makers' tiles, darkened for a dark map; the route and the marker stay in the theme's colours.
- **Light or dark**: chips above the map (Auto, Light, Dark) draw it light or dark whatever the theme; Auto follows the theme. The other kind's colours are the scheme's own light or dark variant (Everforest's light one on Everforest dark); a scheme without one (Nord, Dracula) gets them made from its own, each hue kept. The image layers are darkened for dark. The choice is kept while the bar runs; the setting `scheme` sets where it starts, and `ostrobar atlas scheme light` (or `dark`, `auto`) changes it from a script.
- Esc closes it; / goes to the search.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `tiles` | `"https://tile.openstreetmap.org/"` | the map's tiles: an address the tile numbers go after (z/x/y.png); OpenStreetMap's own by default (fine for one person's use; their policy: no heavy use, the credit shown, which the map does) |
| `darken` | `true` | a dark theme darkens the tiles (false: the tiles' own colours always) |
| `zoom` | `14` | how close the map starts (1: the whole world, 19: a house) |
| `locate` | `"auto"` | where you are (⌖, and where routes start): "auto" asks the computer (geoclue), else takes your home (config "home"), else the bar's place; "home" takes your home always, geoclue not asked |
| `layers` | `["osm", "topo", "cycle", "transit", "hot"]` | the layers offered above the map, as chips (one, or none: no chips): "osm" standard, "topo" terrain (OpenTopoMap), "cycle" cycling (CyclOSM), "transit" public transport (ÖPNVKarte), "hot" humanitarian (HOT); each the free server of its makers, for light use, its credit on the map |
| `themed` | `true` | the standard layer in the theme's colours (OpenFreeMap's vector tiles, drawn by MapLibre: the package maplibre-native-qt); false, or MapLibre missing: OpenStreetMap's own tiles |
| `scheme` | `"auto"` | the map light or dark (chips above the map change it while the bar runs): "auto" as the theme, "light", "dark"; the other kind's colours are the scheme's own variant (Everforest light), else made from the theme's; the image layers are darkened for dark |

In your `config.json`: `{ "atlas": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `atlas open "geo:59.33,18.07"` | the map on a place (a geo: link, or a link from a map site) |
| `atlas toggle` | the map open, or closed |
| `atlas place` | the place chosen: its name, a tab, its latitude and longitude (nothing when none is) |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `qt6-location`, `maplibre-native-qt`.

Set-up: `python3 pills/atlas/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

`scripts/atlas.py` asks the services: through the bar's `elements/scripts/places.py`, Photon (komoot) for search as you type and Nominatim for "what's there" (at most one request a second, cached a day), and through `elements/scripts/routes.py`, Valhalla on FOSSGIS's server for routes by car, bike and on foot (turn by turn, in the bar's language), and Transitous for public transport. Every request names the app and its page (`elements/identity.json`), as their terms ask, and carries nothing about you but what you searched for or the route's two ends. The map is QtLocation's, with the layer's tiles, each from its makers' own server (free for light use, their credit always on the map). A map's tile source can't change once it's made, so another layer makes the map anew, where it was. The themed Standard layer is MapLibre's (a plugin of QtLocation's): `scripts/atlas.py style` fetches OpenFreeMap's style ("liberty") at most once a week into `~/.cache/ostrobar/atlas/`, and `scripts/mapstyle.py` gives every layer of it a colour from the theme, by what it draws (water, land, roads, labels), into a file of its own there; the map loads that file, and is made anew for another theme. The relief and the picture fills are left out (they can't follow a theme). MapLibre keeps its tiles in `~/.cache/QtLocation/5.8/tiles/maplibre/`. Each raster layer keeps its own tile cache (the standard one in QtLocation's own folder, the others beside it, `~/.cache/QtLocation/5.8/tiles/osm-<layer>`, at most 20 MB each); a dark theme runs them through `shaders/dark.frag` (built with `qsb` into `dark.frag.qsb`). The credits the services ask for are always on the map.
