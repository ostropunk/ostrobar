# Commands

What the running bar can be told from a terminal, a script or a key:

```sh
ostrobar-rs <target> <function> [arguments]        # ostrobar-rs theme set nord
```

`ostrobar-rs commands` lists all there are now, the pills' own too, and `ostrobar-rs <target>` those of one. What's asked for is
printed. It ends with 0 when it went well, and with 1, and why on stderr, when it didn't or the bar isn't running.

`ostrobar-rs setup` is another thing: [the set-up](../how-to/install.md#the-set-up), which needs no running bar. Nor does
`ostrobar-rs fetch`: fastfetch, its logo the bar's pill, which rolls until it settles (`--loop`: until a key is pressed; `--help`: the rest).

| | |
|---|---|
| `ostrobar-rs restart` | The bar starts again (`bar restart`) |
| `ostrobar-rs log` | What the bar and its pills have said since the computer started, from the system's journal. `-f` follows it; it takes what `journalctl` does |
| `ostrobar-rs report` | What a report of a fault needs, to paste: versions, pills, missing packages, the config's problems, and the log's warnings. Your home folder shows as `~`, mail addresses as `<address>`. Read it through before you post it |

In bash, Tab completes all of them.

## The bar

| Target | Function | |
|---|---|---|
| `bar` | `nav` | The keyboard to the bar of the screen you're on, and back |
| | `navTo <pill>` | Straight onto that pill |
| | `restart` | It starts again |
| | `pills` | Every pill on every screen, as JSON: where it is, whether it opens a card, and `open`: `peek`, `full` or null (for scripts and tests) |
| `config` | `problems` | What the ⚠ lists, or "none" |
| | `open` | Your config in your editor |
| `automations` | `now` | What the [automations](../how-to/automations.md) say now, and until when |
| | `pause`, `setPause true` or `false`, `pauseState` | The night light, until its automation ends |
| `mode` | `get` | The [mode](../how-to/bar-modes.md) the bar is in |
| | `set <name>`, `off` or `auto` | That one; none, whatever the windows; or as the windows have it |
| | `toggle [name]` | On, going to its window or starting it; off if it was on |
| `theme` | `get` | The theme now |
| | `set <scheme>/<variant>` or `set <scheme>` | Another for now: until your config's `theme` changes. A scheme alone: its variant that's light or dark as now |
| | `light`, `dark`, `toggle` | The same scheme's light or dark variant |
| `lang` | `get`, `set <code>` | The language, for now in the same way |
| `location` | `get`, `home` | The bar's place, and your home: name, latitude, longitude. Nothing when there's none |
| | `set <name> <lat> <lon>`, `setHome <name> <lat> <lon>` | Another: `setHome "Storgatan 1" 59.33 18.06`. Kept in the keyring. Without one it's written in `config.json`, and the answer says so. A keyring that isn't unlocked, or that has a place of yours and isn't running: nothing's changed |
| | `clearHome` | Your home is forgotten. A bar that was at home stays where it is |
| | `atHome true` or `false` | Whether the bar's place is your home: one place kept, not two |
| `share` | `catalog` | What the pills on the bar take and answer, and whether you have it on, as JSON |
| | `send <type> <data> [label]` | Something for a pill to show, `geo` `geo:59.33,18.07`. With more than one that takes it you're asked which |

## The pills

A pill says its commands itself, and has 10 s to answer one. 

| Pill | Functions |
|---|---|
| `clock` | `timer`: its panel, and away again. `timer start <minutes>`, `timer toggle`, `timer setRunning true` or `false`, `timer reset`, `timer state`: each answers `running`, `paused` or `stopped` (`fire` is for its systemd timers). `alarm`: the page with the alarms, and away again. `alarm add 07:30` (once), `alarm remove 07:30`, `alarm stop`, `alarm snooze` |
| `example` | `count` (how many times it's been clicked), `reset` |
| `launcher` | `toggle`: all of it, and away again. `mode apps`, `emoji`, `symbols`, `kaomoji` or `clipboard`: on that tab. `search <text>`: with that typed in |
| `music` | `toggle`: the player, and away again. `peek`: the track's card. `playPause`, `setPlaying true` or `false`, `playState`: answer `playing`, `paused` or `no player`. `next`, `previous` |
| `system` | `get`: the CPU, the memory and the CPU's temperature |
| `updates` | `check`: now. `update`: in a terminal. `count`: how many wait |
| `atlas` | `toggle`. `open "geo:59.33,18.07?q=Name"`. `place`: the one chosen, its name, a tab, where it is. `scheme light\|dark\|auto`, or nothing: as the setting has it |
| `mail` | `toggle`, `compose`, `fullscreen`, `unlock` |
| `phone` | `ring`. `status`: whether it can be reached, and its battery |
| `capture` | `toggle`: the card. `shot area\|window\|screen`. `record`: starts one as the last was, or stops it; `stop`. `replay`: the replay buffer on or off; `setReplay true\|false`, `replayState`; `save`: its last seconds. `stream`, `setStream true\|false`, `streamState`. Those with a state answer `on` or `off`: what was asked for, as it begins a moment later |
| `departures` | `toggle`: the card, and away again. `refresh`: the board, now |
| `calendar` | `peek`: the month. `open`: the whole calendar |
| `weather` | `refresh`: a new forecast, if the one there is is older than 10 minutes. `setup`: opens the card to change place or service |
| `settings` | `open`, `close`, `section theme`, `editor`, `look`, `bar`, `keys`, `dateTime`, `units`, `privacy`, `pills`, `apps`, `access`, `captures` or `automations` |

## From a key

Those with a key of their own, or that can have one, are in [keys](keys.md#anywhere-on-the-desktop). Any other, in `hyprland.lua`:
`hl.bind("SUPER + U", hl.dsp.exec_cmd("ostrobar-rs updates check"))`.
