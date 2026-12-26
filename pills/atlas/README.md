# Map (`atlas`)

A map with search and directions. The map comes from OpenStreetMap.

## Use it

- **Rest the cursor on the pill** to see a small map. Start typing to search.
- **Click the pill** to open the large map. Drag to move it, and use the wheel to zoom.
- **Right-click on the map** to see what is there.
- **Get directions:** choose a place, and then car, bike, walking or public transport. *Start here* makes a place the start of your
  next trip.
- **Send a route to your phone:** first [turn on](../../docs/how-to/pills-together.md#turn-it-on) `phone.send`. Then get directions, and choose your phone under
  *Send the route to*. It opens in Google Maps there.
- **Change how the map looks:** choose between standard, terrain, cycling, public transport and humanitarian. You can also make it light or
  dark, or let it follow the theme.
- **Change the bar's place:** choose a place and press ⌂. The weather and the calendar then use it.
- **Start over:** the crosshair button clears the place and the route, and shows where you are.

## Set it up

You can use the map without this. Run it if you want location links (`geo:`) to open in the map, or if the map can't find where you are:

```sh
ostrobar setup --pill atlas
```

## Shortcuts

| Key | What it does |
|---|---|
| `/` | Search |
| `F11` or `z` | Full screen |
| Arrow keys | Move the map |
| Page Up, Page Down | Zoom in, zoom out |
| Home | Go back to the place you chose, or to where you are |

You can [change `/`, `F11` and `z`](../../docs/reference/keys.md).

## Together with other pills

Turn these on under ⚙ → **Pills**. [More about sharing](../../docs/how-to/pills-together.md).

| Name | What you get |
|---|---|
| `atlas.show` | You can send a place from another pill to see it on the map. The calendar can also tell you when to leave |
| `atlas.route` | You can see a trip from the departures pill on the map |
| `atlas.scheme` | Automations can make the map light or dark |

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "atlas": { "zoom": 12 } }` instead of `"atlas"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `zoom` | `14` | How close the map starts, from 2 (the world) to 19 (a house) |
| `scheme` | `"auto"` | `"light"`, `"dark"`, or `"auto"` to follow the theme |
| `locate` | `"auto"` | `"auto"` asks the computer where you are. `"bar"` always uses the bar's place |
| `layerChoices` | all | The kinds of map to choose from: `"osm"` (standard), `"topo"` (terrain), `"cycle"`, `"transit"` and `"hot"` (humanitarian) |
| `themed` | `true` | Draws the standard map in the theme's colours |
| `darken` | `true` | Makes the other maps darker when the theme is dark |
| `tileServer` | OpenStreetMap | The server for the standard map when `themed` is `false` |

## What it needs

- `curl`
- `geoclue`, and Wi-Fi, if you want the map to find where you are. Otherwise it uses the bar's place

The map uses free services run by volunteers, meant for light, personal use. [Privacy](../../docs/reference/privacy.md) says what each of them
gets, and [THIRD-PARTY.md](../../THIRD-PARTY.md#the-map) has their terms.
