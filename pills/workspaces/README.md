# Workspaces (`workspaces`)

Shows your workspaces: first those with numbers, then those with names, and last Hyprland's special workspaces.

| You see | It means |
|---|---|
| Highlighted | The workspace you are on |
| ◉ | It is shown on a screen |
| ⚠ | A window there wants your attention |

## Use it

- **Click** a workspace to go there.
- **Turn the wheel** to go to the next or previous one. Special workspaces are skipped.
- **Rest the cursor** on a workspace that isn't shown to see its windows. Click a window to go to it.
- **Right-click** to keep that list open, with pictures of the first six windows.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "workspaces": { "windowList": false } }` instead of `"workspaces"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `hidden` | `["special:music", "special:signal"]` | Workspaces to leave out. These two have [pills](../musicClient/README.md) [of their own](../signal/README.md) |
| `windowList` | `true` | Shows a workspace's windows when you rest the cursor on it |
| `pictures` | `true` | Shows pictures of the windows when you right-click. With `false`, you see the list instead, if `windowList` is on |

## What it needs

- Hyprland
