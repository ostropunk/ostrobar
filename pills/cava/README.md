# cava

Audio bars in the theme's colours, only while something plays on this computer (not while another
device plays: KDE Connect's mirrors of your phone's players don't count).

Beside a card that grew out of a neighbouring pill (the music player, when it's at its box's end),
cava uses the room its box offers there (`PillBox.sideRoomOf`), whoever's card it is: beside a peek
its bars grow taller, down to the card's bottom; beside an expanded card the bars in the bar give way
to a strip down the card's whole side, reaching out from it. On either side of the bar, and on the
bottom edge (growing up). On the side the card grows over there's no room: cava stays a tab.

In the bar, `direction` sets where the bars grow from: "up", "down" or "center".

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `bars` | `12` | 2–64 |
| `framerate` | `30` | 10–60 frames a second |
| `direction` | `"up"` | the bars in the pill: "up", "down" or "center" (out from the middle) |
| `optional` | `true` | on a narrow screen it gives way first (and comes back with room for it all) |

In your `config.json`: `{ "cava": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `cava`, `pipewire`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

`Cava.qml` runs one cava for every monitor, with its own config in the bar's state folder (`~/.config/cava` is left alone): raw output, 0–100 per bar. It runs only while an MPRIS player on this computer plays and a pill shows it (`players.js`: which players count; KDE Connect's `kdeconnect.mpris_*` mirrors don't).
