# Music player (`musicClient`)

A button that shows or hides your music player.

## Use it

Click the pill to show the player, and click again to hide it. If it isn't running, it starts.

The player has a hidden workspace of its own, so it doesn't take up room among your other windows.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "musicClient": { "command": "spotify" } }` instead of `"musicClient"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `command` | `"kitty --title rmpc rmpc"` | The command that starts your music player |
| `workspace` | `"music"` | The name of its workspace |

If you change `workspace`, also change `hidden` for the [workspaces pill](../workspaces/README.md), so that it isn't shown there.

## What it needs

- Hyprland
- A music player. The usual one is `rmpc`, in the terminal `kitty`
