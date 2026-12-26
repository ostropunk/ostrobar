# Power (`power`)

Locks, suspends, hibernates, restarts or shuts down the computer.

Click the pill and choose. For hibernate, restart and shut down, you have to press twice, so that it doesn't happen by mistake.

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "power": { "lockCommand": "swaylock" } }` instead of `"power"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `lockCommand` | `"pidof hyprlock \|\| hyprlock"` | The command that locks the screen |

## What it needs

- `systemd`
- `hyprlock`, or another program that locks the screen
