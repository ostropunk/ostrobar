# tray

The apps' tray icons. Left click: the app's action; middle: its second action; right: its menu.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `hiddenIds` | `["nm-applet", "blueman"]` | tray icons left out, by their id (the bar has its own network and Bluetooth pills) |

In your `config.json`: `{ "tray": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): none besides the bar's own.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
