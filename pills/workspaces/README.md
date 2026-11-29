# workspaces

A button per workspace, with its icon. Click goes there; scroll steps through them. The focused one is highlighted, an urgent one marked. Hovering one that isn't on a screen shows what's open there: each window's app icon and title; a click on one goes to it (↑/↓ with the keyboard). While a card is open its workspace's tab is in the accent colour. A right click keeps it open with each window as a still picture of itself (the first six; taken as it opens, gone when it closes), the rest as rows. `"thumbnails": false`: the rows only.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `hidden` | `["special:music", "special:signal"]` | workspaces left out, by name (these two have pills of their own: musicClient's workspace, signal) |
| `preview` | `true` | hovering a workspace that isn't on a screen shows its windows (a click goes to one) |
| `thumbnails` | `true` | a right click keeps that card open with the first six windows as a still picture of themselves |

In your `config.json`: `{ "workspaces": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprland`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
