# Signal (`signal`)

A button that shows or hides Signal, with the number of unread messages.

## Use it

Click the pill to show Signal, and click again to hide it. If it isn't running, it starts. The icon is faint while Signal has no window.

Signal has a hidden workspace of its own, so it doesn't take up room among your other windows.

## If Signal opens in the wrong place

If Signal keeps running in the background without a window, its next window can open among your other windows. This line in `hyprland.lua` prevents it:

```lua
hl.window_rule({ match = { class = "^signal$" }, workspace = "special:signal silent" })
```

## Together with the notifications

With `signal.ownNotifications` turned on, Signal messages aren't also listed under the bell. They still pop up. This also goes for Signal messages from your
phone. [More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**, or in `config.json`.

| Setting | Default | What it does |
|---|---|---|
| `command` | `"signal-desktop"` | The command that starts Signal |
| `workspace` | `"signal"` | The name of its workspace |

If you change `workspace`, also change `hidden` for the [workspaces pill](../workspaces/README.md), so that it isn't shown there.

## What it needs

- Hyprland
- `signal-desktop`
