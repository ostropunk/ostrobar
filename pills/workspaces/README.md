# workspaces

A button per workspace, with its icon. Click goes there; scroll steps through them. The focused one is highlighted, an urgent one marked.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `hidden` | `["special:music", "special:signal"]` | workspaces left out, by name (these two have pills of their own: musicClient's workspace, signal) |

In your `config.json`: `{ "workspaces": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprland`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
