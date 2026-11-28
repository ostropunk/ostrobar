# Commands

Every command the bar answers, for keybinds and scripts:

```sh
qs -p ~/.config/quickshell/ostrobar ipc call <target> <function> [arguments]
```

A command acts on the bar of the focused monitor. In `hyprland.lua`:
`hl.bind(mainMod .. " + M", hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call music toggle"))`.

## The bar

| Target | Function | |
|---|---|---|
| `bar` | `nav` | the keyboard to the bar, and back ([keys](keys.md#the-bar-superb)) |
| | `navKey <key>` | a key while the keyboard is on the bar: `left`, `right`, `up`, `down`, `space`, `enter`, `esc`, or `type:<text>`; prints where it is (for tests) |
| | `pills` | every pill on every monitor as JSON: monitor, name, position, size, whether it opens a card (for tests) |
| `config` | `problems` | what the ⚠ lists, or "none" |
| | `open` | your config in your editor |
| | `restore` | the last version that worked (your file backed up first) |
| | `reset` | the defaults (your file backed up first) |
| `theme` | `set <scheme>/<variant>` | switch theme, for now (your config's `theme` wins when changed) |
| | `get` | the theme now |
| | `light` · `dark` · `toggle` | the current scheme's light or dark variant (the one used last) |
| | `apply` | write the apps' theme files again |
| `lang` | `set <code>` · `get` | the language |
| `location` | `set "<name>" <lat> <lon>` · `get` | the bar's place (written into your config) |
| `rules` | `now` | what the rules say now |
| | `pause` | pause the night light, or go on, until its rule's time ends |
| `installs` | `check` | look for new and removed apps now |
| | `list` | what's waiting for an answer |
| | `setup <apps>` | hook up these apps (a terminal runs `./install.sh --apps …`) |

## The pills

Each pill's README has its own, with more on each.

| Target | Functions | Pill |
|---|---|---|
| `calendar` | `peek` · `open` | [calendar](../../pills/calendar/README.md) |
| `capture` | `shot area\|window\|screen` · `record` · `stop` | [capture](../../pills/capture/README.md) |
| `clock` | `timer` · `alarms` | [clock](../../pills/clock/README.md) |
| `timer` | `start <minutes>` · `toggle` · `reset` | [clock](../../pills/clock/README.md) |
| `alarm` | `add HH:MM` · `remove HH:MM` · `stop` · `snooze` | [clock](../../pills/clock/README.md) |
| `departures` | `toggle` | [departures](../../pills/departures/README.md) |
| `launcher` | `toggle` · `mode apps\|emoji\|symbols\|kaomoji\|clipboard` · `search "text"` | [launcher](../../pills/launcher/README.md) |
| `mail` | `toggle` · `compose` · `fullscreen` · `unlock` | [mail](../../pills/mail/README.md) |
| `music` | `toggle` · `peek` · `playPause` · `next` · `previous` | [music](../../pills/music/README.md) |
| `notifs` | `toggle` · `dnd` · `clear` · `open` · `reply` | [notification](../../pills/notification/README.md) |
| `phone` | `ring` · `status` | [phone](../../pills/phone/README.md) |
| `settings` | `open` · `toggle` · `close` · `section theme\|look\|bar\|dateTime\|units\|pills\|apps\|rules\|wallpaper` | [settings](../../pills/settings/README.md) |
| `system` | `get` | [system](../../pills/system/README.md) |
| `updates` | `check` · `update` · `count` | [updates](../../pills/updates/README.md) |
| `weather` | `refresh` · `setLocation "<name>" <lat> <lon>` | [weather](../../pills/weather/README.md) |

`alarm fire` and `timer fire` exist too: the systemd timers call them when an alarm is due.
