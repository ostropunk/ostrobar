# Another bar while something's going on

A mode is another bar for as long as one of its windows is there: a game, a film, work. In `~/.config/ostrobar/config.json`:

```json
{ "modes": { "game": {
    "when": { "apps": ["^steam_app_"], "titles": ["Big.?Picture"], "steam": true, "background": true },
    "bar": { "right": ["notification", "sound"] },
    "overlay": true,
    "open": "steam steam://open/bigpicture",
    "notifications": { "popups": ["discord"], "bell": ["discord", "signal"] }
} } }
```

| | |
|---|---|
| `when` | `apps` and `titles`: its windows, as patterns; case doesn't matter. `steam`: any game Steam started. They count when they're on a screen, or anywhere with `background`. Without `when` only its key turns it on |
| `bar` | Its rows, on every screen. `false`: no bar. Left out: the bar as it is. Pills that aren't in it stop until the mode ends |
| `giveWay` | Its own steps where there's little room |
| `overlay` | The bar is over fullscreen windows |
| `open` | What its key starts when it has no window |
| `notifications` | `popups` and `bell`: the apps that pop up, and those in the bell's list, as patterns; left out: all. `streams`: the groups of popups that show. The others come when the mode ends. Critical ones always come, unless `critical` is `false` |

With several at once the first in the file is on. Game mode comes with the bar.

## From a key

`ostrobar-rs mode toggle game`. The mode is on: off, until its windows are gone. It isn't: to its window, or `open` is started. With no name: the
first mode that has an `open`.

`ostrobar-rs mode set game`, `off` (none, whatever the windows) or `auto` (the windows decide) does it by hand; `mode get` says which is on.
