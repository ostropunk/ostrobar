# battery

The laptop's battery; on a computer without one it doesn't show.

## Using it

- The pill: the level as an icon (a bolt while it charges) and in %; red when it's low.
- **Hover**: the level, charging or not, the time left or until full, the power it draws, the
  battery's health, and the power profile (saver, balanced, performance) when power-profiles-daemon runs.
- Low on battery (`warnAt`): a notification, once each time it gets there.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `warnAt` | `10` | a notification when it's this low (%), on battery; 0: none |

In your `config.json`: `{ "battery": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `battery get` | the level, what it's doing, the time left |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `upower`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
