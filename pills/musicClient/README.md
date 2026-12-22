# Music program (`musicClient`)

A button that shows or hides your music program.

## Use it

Click the pill to show the program, and click again to hide it. If it isn't running, it starts.

The program has a hidden workspace of its own, so it doesn't take up room among your other windows.

## Settings

Change these under ⚙ → **Pills**, or in `config.json`: `{ "musicClient": { "command": "spotify" } }`.

| Setting | Default | What it does |
|---|---|---|
| `command` | `"kitty --title rmpc rmpc"` | The command that starts your music program |
| `workspace` | `"music"` | The name of its workspace |

If you change `workspace`, also change `hidden` for the [workspaces pill](../workspaces/README.md), so that it isn't shown there.

## What it needs

- Hyprland
- A music program. The usual one is `rmpc`, in the terminal `kitty`
