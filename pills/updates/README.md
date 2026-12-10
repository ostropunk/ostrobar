# updates

Pending package updates (repositories and AUR), only when there are some, or ⚠ when a check failed.

## Using it

- **Hover**: the list. **↻** checks now; **Update** opens a terminal that runs the update.
- It checks a minute after login, then every 6 hours (`checkEvery`), never twice within an hour,
  and tells you about new ones. A check asks your mirror for its package lists and the AUR once.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `helper` | `"auto"` | the AUR helper: auto (the first of yay, paru, pikaur), one of them, or none |
| `terminal` | `""` | runs the update; "": the bar's terminal ($TERMINAL, else the first one installed) |
| `checkEvery` | `6` | hours between checks while the bar runs (at least 1); 0: only at login and when you press ↻ |

In your `config.json`: `{ "updates": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `updates check` | check now |
| `updates update` | run the update |
| `updates count` | how many |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `pacman-contrib`, `libnotify`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

`scripts/updates.py` checks (the repositories with `checkupdates`, which syncs into a database of its own, never a half `pacman -Sy`; the AUR with the helper's `-Qua`) into `~/.cache/ostrobar/updates.json`, which `Updates.qml` watches. A notification only for packages new since the last check. Update runs the helper's `-Syu` (else `sudo pacman -Syu`) in a terminal, checks again, and waits for Enter. The bar itself never updates anything.
