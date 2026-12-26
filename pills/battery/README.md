# Battery (`battery`)

Shows how full a laptop's battery is, and whether it is charging. On a computer without a battery, the pill isn't shown.

## Use it

Click the pill to see how much time is left, how much power is used and the battery's health. You can also choose a power profile there.

You get a notification when the battery is low.

`ostrobar battery get` shows the level in a terminal.

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "battery": { "warnAt": 15 } }` instead of `"battery"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `warnAt` | `10` | Warns you at this level, in %. `0` turns the warning off |

## What it needs

- `upower`
- `power-profiles-daemon`, for the power profiles
