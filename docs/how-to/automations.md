# Change things by themselves

An automation holds at a time, in some weather, during an event or while an app is open, and does something meanwhile. ⚙ → Automations has a
form for each. `forecast`, `event` and `set` are only in `~/.config/ostrobar/config.json`; the form leaves them as they are:

```json
{ "automations": [
    { "from": "sunrise", "to": "sunset-00:30", "variant": "light" },
    { "from": "sunset-00:30", "to": "sunrise", "variant": "dark", "nightLight": 3500 },
    { "from": "23:00", "to": "07:00", "dnd": true },
    { "from": "09:00", "to": "17:00", "repeat": { "every": "week", "days": ["mon", "tue"] }, "mode": "work" },
    { "app": "steam", "launch": "discord", "close": true }
] }
```

## When

All that one says has to be so. Without `from` and `to`: all day.

| | |
|---|---|
| `from`, `to` | `HH:MM`, `sunrise` or `sunset` at the bar's place, with `+01:00` or `-00:30` if you like. Over midnight it belongs to the day it starts |
| `repeat` | `every`: `day`, `week` (`days`: `["mon"]`), `month` (`days`: `[1, 15]`) or `year` (`between`: `["12-01", "02-28"]`). `interval`: every other is 2. `start`, `until`: `YYYY-MM-DD` |
| `weather` | One or several of `clear`, `partly`, `cloudy`, `fog`, `rain`, `sleet`, `snow`, `thunder` |
| `forecast` | The same, now or `within` so many hours (3) |
| `temperature` | `below`, `above` or both, in °C |
| `event` | `true`: while any event with a time is on. Or words from its title, or its calendar's name |
| `app` | While one of its windows is open: patterns, case doesn't matter |

The weather needs the weather pill with `"weather.now": true` in `"extras"`, events the calendar with `"calendar.add": true`. They can be
background services.

## What

For each, the first automation that has it and holds.

| | |
|---|---|
| `variant` | `light` or `dark`, in the theme you have |
| `theme` | `nord/dark`. The theme stays when the time ends |
| `dnd` | `true`: do not disturb. Needs `"notification.dnd": true` in `"extras"` |
| `nightLight` | A warmer screen, in kelvin. Needs `hyprsunset` running: `hyprsunset --identity` at login. Paused while a window in `"nightLightExceptions"` is shown |
| `wallpaper` | A picture, or a folder with some. The theme's [wallpaper](../reference/theme-apps.md#the-wallpaper) again when the time ends |
| `mode` | A [mode](bar-modes.md) for the bar. A mode's own windows win over it |
| `set` | `{ "brightness": 30, "map-scheme": "dark" }`, to the pill that takes it. As it was before when the time ends |
| `launch` | A command, started each time the automation begins. `close`: stopped when it ends |

What you change by hand holds until the next automation starts or ends. `"automationsOn": false` turns them all off, as does the switch under ⚙ → Theme, which also says what they do now.

`ostrobar-rs automations now` says what holds. `automations pause` pauses the night light until its time ends, and again: back.
