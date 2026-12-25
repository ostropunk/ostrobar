# Power (`power`)

Locks, suspends, hibernates, restarts or shuts down the computer.

Click the pill and choose. For hibernate, restart and shut down, you have to press twice, so that it doesn't happen by mistake.

## Settings

Change this under ⚙ → **Pills**, or in `config.json`: `{ "power": { "lockCommand": "swaylock" } }`.

| Setting | Default | What it does |
|---|---|---|
| `lockCommand` | `"pidof hyprlock \|\| hyprlock"` | The command that locks the screen |

## What it needs

- `systemd`
- `hyprlock`, or another program that locks the screen
