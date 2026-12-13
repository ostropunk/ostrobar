# tray

The apps' tray icons. Left click: the app's action; middle: its second action; right: its menu.

The menu opens under the icon on a top bar and beside the bar on a side bar: down from the icon, or
up from it in the bar's last section. It stays on the screen at its own size. On a side bar the icons
stand one under the other, evenly spaced, also when an app's icon is missing (the app glyph stands in).
Known issue: on a right or bottom bar the menu doesn't show yet.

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
