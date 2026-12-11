# notification

The notification daemon: the bell with the count, every notification in its card, and popups for new ones.

## Using it

- **Hover or click**: every notification, with their buttons and reply fields.
- New ones pop up under the bell (above it on a bottom bar), newest nearest the bar, while no card is open. At most 4 at a time: more wait their turn, each popup staying `popupSeconds`; the edges of cards behind the last one show "+N" (a click opens the list).
- **Modes** (config `"modes"`: `"notifications"`): while a mode is on, only the apps it allows pop up or show in the bell; the rest wait, with a dot on the bell, and come back when it ends: the newest 4 as popups, "+N" for the rest. Critical ones come through unless the mode says `"critical": false`.
- A screen reader hears each new popup ("Notification from Signal: …"; `"announce": false` turns that off, the list is read either way), and how many came during a mode when it ends.
- **Shown once**: what another pill on the bar shows itself is left out of the list (its popup still comes): the mail pill's new mail, Signal's messages, each an extra you turn on (`mail.notices`, `signal.notices`; [extras](../../docs/reference/extras.md)). The same news from two apps within 10 minutes (the same sender and subject: your phone's mail app and the bar's mail; or the same sender and message: your phone's Signal through KDE Connect and Signal Desktop) is one notification, "also from" the other app; dismissing it takes both.
- **Streams** (setting `"streams"`): popups in groups, each in its own place and seen by screen captures or not (below).
- **Without a bell on the bar** of the screen they pop up on (the pill kept as a background service, or a monitor without it): notifications still pop up, in the top-right corner of that screen, clear of the bar.
- **Middle-click**: do not disturb.
- The history survives restarts (without the apps' buttons and reply fields).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `popupSeconds` | `6` | how long a popup stays (hover keeps it); at most 4 show, the next waits |
| `announce` | `true` | a new popup said to a screen reader (the bell's list is read either way) |
| `streams` | `[{"name": "rest"}]` | groups of popups, each in its own place, seen by captures or not (README: Streams) |

In your `config.json`: `{ "notification": { "<setting>": … } }`.
<!-- /generated -->

## Streams

A stream is a group of popups with its own place on the screen and its own say in what recordings,
screenshots and screen sharing show. The first stream that matches a notification takes it:

```jsonc
"notification": {
    "streams": [
        { "name": "chat", "apps": ["discord", "twitch"], "captured": true,
          "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40, "y": 40 } },
        { "name": "rest", "captured": false }
    ]
}
```

**Placing them by hand:** ⚙ All settings → Pills → notification → streams → *Place on the screen*.
A card for each stream shows over every screen: drag it, or Tab to it and move it with the arrows
(Shift: a pixel at a time); S puts it on another screen, B back under the bell; Enter saves its
`"where"`, Esc leaves it as it was. The other keys (`apps`, `captured` …) are set in config.json.

Here viewers of a stream or a recording see the chat popups; every other popup is on your screen
only, and left out of the picture with the bar (config `"captures"`).

| Key | |
|---|---|
| `name` | the stream's name (letters, digits, `-`) |
| `apps` | patterns for the app (desktop entry or name), as in a mode; left out: every app |
| `urgency` | `["low", "normal", "critical"]`, any of them; left out: every urgency |
| `where` | `"bell"` (under the bell, the default) or `{ "screen": "focused" or a monitor's name, "corner": "top-left", "top-right", "bottom-left" or "bottom-right", "x": …, "y": … }` (pixels from that corner) |
| `captured` | `true`: screen captures show it; `false`: left out. Default: as config `"captures"`' `"noNotifications"` says. The streams under the bell share one window: it's seen if one of them says `true` |
| `overlay` | `true`: over full-screen windows; default: as the mode's bar |

- A stream with neither `apps` nor `urgency` takes the rest; without one, a `"rest"` stream under the bell is made.
- Each stream shows at most 4 popups; more wait their turn in it, "+N" at its edge.
- A mode can name the streams that pop up while it's on: `"modes": { "game": { "notifications": { "streams": ["chat"] } } }`; the others wait, as with `"popups"`.
- A stream away from the bell needs the capture plugin (config `"captures"` in [config.md](../../docs/reference/config.md)) to be left out of a capture rather than painted black.

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `notifs toggle` | the card |
| `notifs dnd` | do not disturb on ⇄ off (for a keybind); answers `on` or `off` |
| `notifs setDnd true` / `false` | do not disturb on / off, whatever it was; answers `on` or `off` |
| `notifs dndState` | `on` or `off`, changing nothing |
| `notifs clear` | clear them |
| `notifs open` | open the newest |
| `notifs reply` | reply to the newest that can be answered |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `wl-clipboard`, `hyprland`, `gawk`, `dbus`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

No other notification daemon running (mako, dunst, swaync): only one program can get the
notifications. The install helper says how to stop one. One that has them anyway (it was running
when the bar started, or D-Bus started it while the bar restarted) turns the bell into a warning
sign; its card says which program and what to do: uninstall that program (the bell takes over by
itself once it's gone), or keep it and **Take the pill off the bar** (`ostrobar --pills-remove
notification`). The bar says so in a notification once too, which that program shows.

## How it works

`Notifs.qml` is the daemon. Popups (`popup`) wait while a card is open (`anyCardOpen`).
