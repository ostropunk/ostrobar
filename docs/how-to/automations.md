# Automations

An automation changes something for you at a certain time, or when something happens. Some examples:

- a light theme by day and a dark one after sunset
- do not disturb at night
- Discord starts when you start Steam

## Make an automation

1. Click ⚙ and choose **Automations**.
2. Add one, and choose when it should be active and what it should do.

What it changed goes back to normal when it ends, except the theme, which stays. That is why the example below has one automation for the day and one for the night. If you change something by hand meanwhile, your change stays until the next
automation starts or ends.

If two active automations change the same thing, the one highest in the list decides.

To turn all of them off, use the switch under ⚙ → **Automations** or **Theme**. It also shows what they are doing now.

## Write them in the settings file

Automations are kept in `~/.config/ostrobar/config.json`:

```json
{ "automations": [
    { "from": "sunrise", "to": "sunset", "variant": "light" },
    { "from": "sunset", "to": "sunrise", "variant": "dark", "nightLight": 3500 },
    { "from": "23:00", "to": "07:00", "doNotDisturb": true },
    { "app": "steam", "launch": "discord", "close": true }
] }
```

`doNotDisturb` and some other settings [need something turned on](#what-some-of-them-need) first.

Three settings, `forecast`, `event` and `set`, can only be written here. ⚙ leaves them as they are.

### When it is active

If you give several conditions, all of them must be true. Write both `from` and `to`, or neither. Without them, it can be active all day.

| Setting | What to write |
|---|---|
| `from`, `to` | A time (`22:30`), `sunrise` or `sunset`. You can add or subtract time: `sunset-00:30` is half an hour before sunset |
| `repeat` | Which days. See below |
| `weather` | One or more of `clear`, `partly`, `cloudy`, `fog`, `rain`, `sleet`, `snow` and `thunder` |
| `forecast` | The same words, for the coming hours. `within` sets how many hours, at most 12: `"forecast": "rain", "within": 6`. The default is 3 |
| `temperature` | `{ "below": 0 }`, `{ "above": 25 }` or both, in °C |
| `event` | `true` during any calendar event that has a time. Or write words from the event's title, or the name of its calendar |
| `app` | An app, or a list of apps, for as long as one of their windows is open. Write the names as [under `apps` for a mode](bar-modes.md#all-settings-of-a-mode) |

**Under `repeat`:**

| `every` | Also write |
|---|---|
| `day` | |
| `week` | `"days": ["mon", "tue"]` |
| `month` | `"days": [1, 15]` |
| `year` | `"between": ["12-01", "02-28"]` |

This one gives a light theme during working hours, every other week:

```json
{ "from": "08:00", "to": "16:00", "repeat": { "every": "week", "days": ["mon", "tue"], "interval": 2, "start": "2026-12-28" }, "variant": "light" }
```

- `"interval": 2` means every other day, week and so on.
- `start` and `until` are the first and last date, such as `2026-12-24`.
- An automation that runs past midnight belongs to the day it starts.

### What it does

| Setting | What it does |
|---|---|
| `variant` | `light` or `dark`: changes your theme to its light or dark version. It stays when the automation ends |
| `theme` | Changes to another theme, such as `nord/dark`. It stays when the automation ends |
| `doNotDisturb` | `true` turns on do not disturb |
| `nightLight` | Makes the screen warmer. The number is a colour temperature: 3500 is warm, and lower is warmer |
| `wallpaper` | Shows a picture, or one from a folder |
| `mode` | Turns on a [mode](bar-modes.md). A mode that is on because of an open window goes first |
| `set` | Tells a pill to change something: `{ "brightness": 30, "map-scheme": "dark" }` |
| `launch` | Runs a command when the automation starts. With `"close": true`, the program is closed when the automation ends |

## What some of them need

| To use | You need |
|---|---|
| `weather`, `forecast`, `temperature` | The weather pill, and [`weather.now`](pills-together.md) turned on |
| `event` | The calendar pill, and [`calendar.add`](pills-together.md) turned on |
| `doNotDisturb` | The notification pill, and [`notification.doNotDisturb`](pills-together.md) turned on |
| `set` with `brightness` or `map-scheme` | [`brightness.screen` or `atlas.scheme`](pills-together.md) turned on |
| `nightLight` | The program hyprsunset, started at login with `hyprsunset --identity` |

## Pause the night light

`ostrobar nightLight toggle` turns the night light off until its time ends. Run it again to turn it back on.

The night light also pauses while you watch video, edit pictures or video, play a game, or have a window in fullscreen. The setting `"nightLightExceptions"` has the list of
apps.

`ostrobar automations now` shows what is active.
