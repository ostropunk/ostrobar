# musicClient

Shows or hides your music client on a special workspace of its own. While nothing's there, a click starts it there (no window rule needed). Hide the workspace in the workspaces pill too (`hidden`).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `workspace` | `"music"` | the special workspace it lives on (special:music); hide it in the workspaces pill too |
| `command` | `"kitty --title rmpc rmpc"` | how it's started when that workspace is empty: straight onto it, no window rule needed |

In your `config.json`: `{ "musicClient": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `rmpc`, `kitty`, `hyprland`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
