# workspaces

A button per workspace, with its icon. Click goes there; scroll steps through them. The focused one is highlighted, an urgent one marked. Hovering one that isn't on a screen shows what's open there: each window's app icon and title; a click on one goes to it (↑/↓ with the keyboard).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `hidden` | `["special:music", "special:signal"]` | workspaces left out, by name (these two have pills of their own: musicClient's workspace, signal) |
| `preview` | `true` | hovering a workspace that isn't on a screen shows its windows (a click goes to one) |

In your `config.json`: `{ "workspaces": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprland`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
