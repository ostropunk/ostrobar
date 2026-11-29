# workspaces

A button per workspace, with its icon. Click goes there; scroll steps through them. The focused one is highlighted, an urgent one marked. Hovering one that isn't on a screen shows what's open there: each window as a still picture of itself (the first six; taken as the card opens, gone when it closes) with its app icon and title, the rest as rows; a click on one goes to it (the arrows with the keyboard). `"thumbnails": false`: rows only.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `hidden` | `["special:music", "special:signal"]` | workspaces left out, by name (these two have pills of their own: musicClient's workspace, signal) |
| `preview` | `true` | hovering a workspace that isn't on a screen shows its windows (a click goes to one) |
| `thumbnails` | `true` | in that card, the first six windows as a still picture of themselves (taken as it opens) |

In your `config.json`: `{ "workspaces": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprland`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
