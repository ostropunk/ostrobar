# Providers of your own

This page is for those who want the weather or the departures from a service that ostrobar doesn't have. It can also be a weather station of your own. A **provider** is a small
program that the pill runs and asks. It can be written in any language, and nothing needs to be rebuilt.

- [Get started](#get-started)
- [The folder](#the-folder)
- [Questions and answers](#questions-and-answers)
- [The weather](#the-weather)
- [Departures](#departures)
- [What the pill looks after](#what-the-pill-looks-after)

## Get started

There is a finished example of each in [`examples/providers`](../../examples/providers), with made-up data:

1. Copy the folder `exampleWeather` to `~/.config/ostrobar/providers/`.
2. Choose it under ⚙ → **Pills** → **Weather**, or in `config.json`: write
   `{ "weather": { "provider": "exampleWeather" } }` instead of `"weather"` where the pill is in `bar`.
3. Change `provider.py` so that it gives the real weather.

**A provider is a program, and can do what any other program can do.** Only use one that you trust. It isn't used until you choose it. The weather tells it where
you are.

## The folder

| File | What it is |
|---|---|
| `Provider.json` | What the provider says about itself |
| `provider` or `provider.py` | The program. `provider` must be executable. `provider.py` is run with `python3` |

The folder's name is what you write in `config.json`. It can have letters, digits, `-` and `_`. If one of the pill's own providers has the same name, that one is used.

```json
{
    "api": 1,
    "pill": "weather",
    "name": "My weather station",
    "credits": [{ "text": "Data from my own roof", "link": "https://example.org" }]
}
```

| Field | What it is |
|---|---|
| `api` | The version of this format: 1 |
| `pill` | The pill it is for: `weather` or `departures` |
| `name` | What the card calls it |
| `credits`? | Where the data comes from, with a link if you like. Many services require it. The card shows the first five. A link starts with `https://` or `http://` |
| `trips`? | Only for `departures`: `true` if it can also plan trips |

## Questions and answers

The pill starts the program once for each question. The question comes on its standard input, as JSON. The program writes the answer as JSON on its standard output,
and ends.

Every question has these fields, and those of the question itself:

| Field | What it is |
|---|---|
| `api` | 1 |
| `ask` | The question, such as `forecast` |

If there is no answer, write an error instead. The text goes to the log, which `ostrobar log` shows:

```json
{ "error": "the station doesn't answer" }
```

What you write on the standard error output goes to the log too. Don't write where the user is or which stop they use there, because people send their log to
others when something is wrong.

Times are always milliseconds since 1970. Numbers have no units: temperatures are in °C, speeds in metres per second and amounts in millimetres. The pill writes them
the way its user has chosen.

## The weather

**`forecast`** has the place as `lat` and `lon`:

```json
{ "api": 1, "ask": "forecast", "lat": 59.33, "lon": 18.07 }
```

The answer has the weather at different times, from now on. One each hour is best, for a week if you can:

```json
{ "forecast": [
    { "at": 1798113600000, "temperature": 2.5, "wind": 4, "gust": 8, "from": 270, "rain": 0.2, "chance": 40, "humidity": 85, "sky": "lightRain" }
] }
```

| Field | What it is |
|---|---|
| `at` | The time |
| `temperature` | In °C |
| `sky`? | How it looks: `clear`, `mostlyClear`, `partlyCloudy`, `cloudy`, `overcast`, `fog`, `rain`, `showers`, `sleet`, `sleetShowers`, `snow`, `snowShowers`, `thunder` or `thunderShowers`. Those with rain, sleet or snow can start with `light` or `heavy`, such as `heavyRain` |
| `wind`?, `gust`? | The wind and its gusts, in metres per second |
| `from`? | Where the wind comes from, in degrees. 90 is from the east |
| `rain`? | How much rain or snow falls until the next time, in millimetres |
| `chance`? | How likely that is, in % |
| `humidity`? | In % |

If the place is outside the area that the provider covers, answer with `{ "error": "…", "outside": true }`. The card then says so.

## Departures

A `stop` in a question is an `id` that the provider has given itself.

| `ask` | Fields | The answer |
|---|---|---|
| `stops` | `name`: what the user typed | `{ "stops": [ … ] }`: the stops that match, the best first |
| `board` | `stop` | `{ "stop": "Central station", "departures": [ … ], "disruptions": [ … ] }` |
| `trip`, if `trips` is `true` in `Provider.json` | `from`: a stop. `to`: `{ "stop": "…" }` or `{ "lat": …, "lon": … }`. `at`?: a time, and `arrive`: whether to arrive by then | `{ "journeys": [ … ] }` |

**A stop** has `id` and `name`, and can have `locality` (the town) and `modes` (a list).

**A mode** is `metro`, `train`, `tram`, `bus`, `boat`, `taxi` or `other`.

**A line** has `name`, and can have `mode`, `color` and `textColor` (as `#rrggbb`).

**A departure:**

| Field | What it is |
|---|---|
| `line` | The line |
| `destination` | Where it goes |
| `at` | When it should leave |
| `expected`? | When it is expected to leave, if that is another time |
| `direction`? | A number for the direction, from 1. The same line has the same number each time |
| `directionName`? | What the line calls that direction |
| `platform`? | The platform, track or stand |
| `cancelled`? | `true` if it doesn't run |
| `disruptions`? | Messages about it, as a list of texts |

**A journey** has `legs`, in order. A leg has `from`, `to`, `leaves` and `arrives`. It also has the `line`, or `"walk": true`, and can have `delay` in minutes and
`shape`: the way on the map, as a list of `[lat, lon]`.

## What the pill looks after

- **How often the weather asks.** Every half hour, or as set with `updateEveryMinutes`. After an error, it waits longer and longer.
- **How often the departures ask.** They ask for a board when the old one is running out, and when the user opens the card or asks for it. By themselves, they ask at most once a minute. After an error, it waits three minutes. For stops while the user types.
- **How many trips.** A list needs six. If you give fewer, you are asked again, with an `at` just after the last trip. The buttons for earlier and later trips ask
  in the same way. Earlier trips are asked for with `arrive` set to `true` and an `at` just before the first arrival. A search is at most three questions, and it
  ends when you give no trips that are new.
- **The time.** A program that hasn't answered after 20 seconds is stopped, with everything it has started. Don't leave anything running in the background.
- **The size.** An answer can be at most 4 MB. The weather uses at most 31 days ahead. Departures use the first 100 departures or trips and 8 stops, and at
  most 300 characters of a text.
- **The values.** What is missing or makes no sense is left out, such as a departure without a time. The rest is shown.
- **What goes wrong.** If the program fails or answers with something else, the card says that it can't be reached. The reason is in
  the log: `ostrobar log`.
- **Your changes.** A changed program is used the next time the pill asks. The same goes for `Provider.json`.
