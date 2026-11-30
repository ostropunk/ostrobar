# notification

The notification daemon: the bell with the count, every notification in its card, and popups for new ones.

## Using it

- **Hover or click**: every notification, with their buttons and reply fields.
- New ones pop up under the bell (above it on a bottom bar), newest nearest the bar, while no card is open. At most 4 at a time: more wait their turn, each popup staying `popupSeconds`; the edges of cards behind the last one show "+N" (a click opens the list).
- **Modes** (config `"modes"`: `"notifications"`): while a mode is on, only the apps it allows pop up or show in the bell; the rest wait, with a dot on the bell, and come back when it ends: the newest 4 as popups, "+N" for the rest. Critical ones come through unless the mode says `"critical": false`.
- A screen reader hears each new popup ("Notification from Signal: …"; `"announce": false` turns that off, the list is read either way), and how many came during a mode when it ends.
- **Middle-click**: do not disturb.
- The history survives restarts (without the apps' buttons and reply fields).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `popupSeconds` | `6` | how long a popup stays (hover keeps it); at most 4 show, the next waits |
| `announce` | `true` | a new popup said to a screen reader (the bell's list is read either way) |

In your `config.json`: `{ "notification": { "<setting>": … } }`.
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
