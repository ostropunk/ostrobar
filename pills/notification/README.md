# notification

The notification daemon: the bell with the count, every notification in its card, and popups for new ones.

## Using it

- **Hover or click**: every notification, with their buttons and reply fields.
- New ones pop up under the bell (above it on a bottom bar), newest nearest the bar, while no card is open.
- **Middle-click**: do not disturb.
- The history survives restarts (without the apps' buttons and reply fields).

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `notifs toggle` | the card |
| `notifs dnd` | do not disturb |
| `notifs clear` | clear them |
| `notifs open` | open the newest |
| `notifs reply` | reply to the newest that can be answered |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `wl-clipboard`, `hyprland`, `gawk`, `dbus`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

No other notification daemon running (mako, dunst, swaync): the install helper says how to stop one.

## How it works

`Notifs.qml` is the daemon. Popups (`popup`) wait while a card is open (`anyCardOpen`).
