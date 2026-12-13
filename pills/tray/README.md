# tray

The apps' tray icons. Left click: the app's action; middle: its second action; right: its menu.

The app's menu opens in a card of the bar's own, as ⏻'s does: the bar's look, the arrows and Enter
to move and choose, a screen reader hearing each entry. A submenu opens in the same card, with
**Back** (or ← / Esc) to the menu above; a check mark shows what's on. The card opens where the bar's
cards do: under the bar on a top bar, beside a side bar at the icon. With the keyboard (Super+B):
Enter on an icon opens its menu. Hovering an icon opens nothing, and on a side bar it doesn't fold
out. The icons stand evenly spaced, also when an app's icon is missing (the app glyph stands in).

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
