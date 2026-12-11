# Change what's on the bar

Everything here goes in your `~/.config/ostrobar/config.json`; save, and the bar follows at once.
Every key: [the config reference](../reference/config.md).

## Add, move or remove a pill

1. Copy `"bar"` from `config.default.json` into your config if it isn't there yet: `bar` is
   always taken whole.
2. Change its rows: a pill's name alone is a box of its own (`"weather"`); pills that share a box
   go in a list under a name (`{ "clock": ["calendar", "clock"] }`). The pills there are:
   [the pills](../../pills/).
3. Save. A mistake shows a ⚠ first in the right row, with what's wrong.

Or run `python3 commands/install.py` and choose the pills there (it writes `bar` anew).

Or ⚙ All settings → Pills → **More pills**: every pill the bar has that isn't on yours, with what it
does and needs. **Add…**, then which bar (when you have more than one: an edge's, a side bar, a
monitor's own rows, a mode's bar), then which row: a terminal fetches it if your install doesn't hold it
yet (an install holds only the pills its config uses; this needs the network), puts it at the end of
that row, offers its packages and runs its set-up. From a terminal: `ostrobar --pills-add <name> --row
right`, with `--bar top|bottom|side-left|side-right`, `--monitor <name>` or `--mode <name>` for another
bar (`ostrobar --places` lists them).

Taking one off is only the config (from a terminal: `ostrobar --pills-remove <name>`, which also
takes it out of the background services): on an install that holds only the pills it uses, its folder goes the
next time the bar starts (not while it runs, so a quick undo keeps it), and once a notification asks
whether to remove the packages the installer put there only for it (default: keep them; a package you
had before is never offered). A full checkout keeps every folder.

## Keep a pill's services without the pill

Some pills do things for the rest of the bar: the clock's alarms take events, the weather answers the
automations, the map and departures say when to leave for an event. To keep that without the pill on the bar:

- ⚙ All settings → Pills: on a pill on the bar, **Background services** → **kept without it**. Then
  take the pill off the bar; its services go on.
- A pill not on the bar: More pills → **Add only background services** (a terminal fetches it, offers
  its packages and runs its set-up, as Add does).
- Or in config.json: `"services": ["clock", "weather"]` (a pill's settings as in a row:
  `{ "weather": { "provider": "metno" } }`). From a terminal: `ostrobar --services-add clock`,
  `ostrobar --services-off clock`.

Which pills have them, and what each does: [the config reference](../reference/config.md#background-services).

## Put the bar at the bottom

⚙ → **All settings →** → **Bar** → **Bar position** → Bottom, or `"barEdge": "bottom"` in your config.

**A bar on both edges**: give each its own rows:

```jsonc
"bar": {
    "top":    { "left": ["workspaces"], "center": [{ "clock": ["calendar", "clock"] }], "right": ["power"] },
    "bottom": { "left": [{ "music": ["musicClient", "music"] }], "center": [], "right": ["sound"] }
}
```

## A second monitor

Its own rows, or the same rows elsewhere:

```jsonc
"monitors": {
    "HDMI-A-1": { "left": ["workspaces"], "center": [{ "clock": ["calendar", "clock"] }], "right": [] },
    "DP-1": { "barEdge": "bottom" },
    "HDMI-A-2": false
}
```

Monitor names: `hyprctl monitors`. `false` leaves a monitor without a bar.

## A narrow screen

On a laptop or with a large scale, the bar shrinks and hides pills in the order of `giveWay`
until the rows fit. Change the order, or `"giveWay": []` to turn it off.

## Some layouts

**Minimal**:

```jsonc
"bar": {
    "left":   ["workspaces"],
    "center": [{ "clock": ["calendar", "clock"] }],
    "right":  ["sound", "network", "notification", "power"]
}
```

**One solid bar**, each row a single box:

```jsonc
"bar": {
    "left":   [{ "left": ["workspaces", "musicClient", "music"] }],
    "center": [{ "center": ["launcher", "calendar", "clock", "notification"] }],
    "right":  [{ "right": ["weather", "bluetooth", "sound", "tray", "network", "power"] }]
}
```
