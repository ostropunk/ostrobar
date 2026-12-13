# Commands

Every command the bar answers, for the terminal, keybinds and scripts:

```sh
ostrobar <target> <function> [arguments]        # ostrobar music next · ostrobar mode set game
```

`ostrobar <target>` alone lists what that target can do, `ostrobar commands` everything the running
bar can do (your own pills' too), and Tab completes both words in bash. `ostrobar` is
`commands/ostrobar`, which the installer links as `~/.local/bin/ostrobar` (with its completion); its
other commands (`check`, `keys`, `report`, `restart`, `fetch`, `install`, `log`, `help`): [commands/](../../commands/README.md).

Underneath, each is a message to the running bar (IPC: Quickshell's `qs ipc`), and works without
`ostrobar` too: `qs -p ~/.config/quickshell/ostrobar ipc call <target> <function> [arguments]`
(`… ipc show` lists them). A command acts on the bar of the focused monitor. In `hyprland.lua`:
`hl.bind(mainMod .. " + M", hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call music toggle"))`
(a bind calls `qs` itself: it doesn't depend on `~/.local/bin` being in Hyprland's PATH).

## The bar

| Target | Function | |
|---|---|---|
| `bar` | `nav` | the keyboard to the bar, and back ([keys](keys.md#the-bar-superb)) |
| | `navTo <pill>` | the keyboard to the bar, straight onto that pill (its name, as `pills` lists it) |
| | `navKey <key>` | a key while the keyboard is on the bar: `left`, `right`, `up`, `down`, `space`, `enter`, `esc`, or `type:<text>`; prints where it is (for tests) |
| | `pills` | every pill on every monitor as JSON: monitor, name, position, size, whether it opens a card and whether it's pinned open (for tests) |
| `config` | `problems` | what the ⚠ lists, or "none" |
| | `open` | your config in your editor |
| | `restore` | the last version that worked (your file backed up first) |
| | `reset` | the defaults (your file backed up first) |
| `theme` | `set <scheme>/<variant>` · `set <scheme>` | switch theme, for now (your config's `theme` wins when changed); a scheme alone: its variant last on, light or dark as now. Prints the theme now, or the ones there are. Tab completes the names |
| | `get` | the theme now |
| | `light` · `dark` · `toggle` | the current scheme's light or dark variant (the one used last) |
| | `apply` | write the apps' theme files again |
| `lang` | `set <code>` · `get` | the language |
| `mode` | `set <name>` · `set off` · `set auto` | a [bar mode](config.md) on by hand, none, or the windows decide again; prints the mode now |
| | `toggle <name>` | that mode off until its windows are gone, or (not on) to its window, or its `"open"` started (a key per mode: Super+G) |
| | `get` | the mode now, and "(by hand)" when set so |
| `location` | `set "<name>" <lat> <lon>` · `get` | the bar's place (written into your config) |
| `automations` | `now` | what the automations say now |
| | `pause` | pause the night light, or go on, until its automation's time ends |
| `installs` | `check` | look for new and removed apps now |
| | `list` | what's waiting for an answer |
| | `setup <apps>` | hook up these apps (a terminal runs `./install.sh --apps …`) |
| `barUpdates` | `check` | look for a newer version of the bar now, and tell what was found, whatever it is ([update the bar](../how-to/update-the-bar.md)) |
| | `update` | put the newer version in now (a fast-forward), then start again, as the notification's Update does |
| | `news` | the What's new window: the changelog's new entries in full, of the update waiting (with Update), or else of the last one that came in |
| | `closeNews` | close that window |
| | `state` | the last check as JSON: `state` (`none`, `failed`, `current`, `behind`, `changed`), what's new, the one told last, whether the window shows (for tests) |

## The pills

Each pill's README has its own, with more on each.

| Target | Functions | Pill |
|---|---|---|
| `battery` | `get` | [battery](../../pills/battery/README.md) |
| `brightness` | `up` · `down` · `keyboardUp` · `keyboardDown` · `set <percent>` · `get` | [brightness](../../pills/brightness/README.md) |
| `calendar` | `peek` · `open` | [calendar](../../pills/calendar/README.md) |
| `capture` | `shot area\|window\|screen` · `record` · `stop` · `replay` · `save` · `stream` | [capture](../../pills/capture/README.md) |
| `clock` | `timer` · `alarms` | [clock](../../pills/clock/README.md) |
| `timer` | `start <minutes>` · `toggle` · `reset` | [clock](../../pills/clock/README.md) |
| `alarm` | `add HH:MM` · `remove HH:MM` · `stop` · `snooze` | [clock](../../pills/clock/README.md) |
| `departures` | `toggle` | [departures](../../pills/departures/README.md) |
| `launcher` | `toggle` · `mode apps\|emoji\|symbols\|kaomoji\|clipboard` · `search "text"` | [launcher](../../pills/launcher/README.md) |
| `mail` | `toggle` · `compose` · `fullscreen` · `unlock` | [mail](../../pills/mail/README.md) |
| `music` | `toggle` · `peek` · `playPause` · `next` · `previous` | [music](../../pills/music/README.md) |
| `notifs` | `toggle` · `dnd` · `clear` · `open` · `reply` | [notification](../../pills/notification/README.md) |
| `phone` | `ring` · `status` | [phone](../../pills/phone/README.md) |
| `settings` | `open` · `toggle` · `close` · `section theme\|editor\|look\|access\|captures\|bar\|keys\|dateTime\|units\|pills\|apps\|automations\|privacy` (`wallpaper`: theme) | [settings](../../pills/settings/README.md) |
| `system` | `get` | [system](../../pills/system/README.md) |
| `updates` | `check` · `update` · `count` | [updates](../../pills/updates/README.md) |
| `weather` | `refresh` · `setLocation "<name>" <lat> <lon>` | [weather](../../pills/weather/README.md) |

`alarm fire` and `timer fire` exist too: the systemd timers call them when an alarm is due.
