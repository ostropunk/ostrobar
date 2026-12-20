# atlas

A map of OpenStreetMap, with search and routes.

## Using it

- **Hover**: a small map of the place you chose, or of the bar's place, with the route. Type to search.
- **Click**: the map. Drag it, zoom with the wheel; the right button says what's there. It stays as you left it while the bar runs.
- **Layers**: standard, in the theme's colours; terrain, cycling, public transport and humanitarian, in their own. Beside them: light, dark, or as the theme.
- **A place**: a route there by car, bike, on foot or by public transport; *Start here* starts the next route from it. ⌂ makes it the bar's place
  (the weather and the calendar go by that).
- **Start over** (the crosshair): no place and no route, the map on where you are. geoclue says where, if it's installed and allows `ostrobar`; else it's the bar's
  place.

## Keys

Yours go in `keys.json` ([keys](../../docs/reference/keys.md)).

| Keys | |
|---|---|
| `/` | Search |
| `F11` or `z` | Full screen |
| Arrows, `Page Up`, `Page Down`, `Home`, on the map | Move it, closer, farther, back to the place |

## Other pills

Turned on with `"extras"`, in ⚙ → Pills or your config:

- `atlas.show`: places sent here are shown; `leave-by` is answered: when to leave to be somewhere in time
- `atlas.route`: a trip (GPX) is drawn, as the departures' map button sends it
- `atlas.scheme`: an automation makes the map `light` or `dark` while it holds

As a service (`"services": ["atlas"]`) it only answers `leave-by`.

## Settings

With their defaults in [AtlasConfig.json](AtlasConfig.json).

## What goes out

The services are run by volunteers: for one person's light use. Each is told the name `ostrobar-atlas`, and:

- OpenFreeMap, or the chosen layer's server: which part of the map you look at. Tiles are kept for a week, at most 50 MB for each layer
- Photon: what you search for, and where the map is
- Nominatim: where you pressed the right button
- Valhalla (FOSSGIS) or Transitous: a route's two ends, and the time

## Requirements

`curl`; `geoclue` to be found by the computer. The services' terms: [THIRD-PARTY.md](../../THIRD-PARTY.md#the-map).
