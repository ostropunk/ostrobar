# notification

The desktop's notification server: a bell with a count, a list of every notification, and popups for new ones.

- **Click or hover**: the list. A click on a notification opens it and goes to its app's window; a right or middle click, ×, or Delete closes it. A link in
  its text opens by a click, or with `o` (the first one).
- **Middle click on the bell**: do not disturb. Only critical ones pop up then. It's kept over a restart.
- **Popups** are under the bell on the screen you're on, at most 4; "+2" says how many more there are, and opens the list. They wait while a card is
  open. One stays under the pointer, while you answer it, and when it's critical.
- **Reply** where the app takes answers: Enter sends, Esc or a click elsewhere cancels. Signal takes none, so the answer is pasted into its
  window, and the keyboard and the clipboard are put back.
- The list keeps still while it's open: one that's closed is greyed, new ones come last and a screen reader says them.
- The same news from two apps within 10 minutes (a phone's and the computer's) is one notification, "also from" the other.
- The last 100 are kept over a restart, without their buttons. ⚙ → Privacy → Forget everything deletes them.

Without a bell on that screen, or only as a service (`"services": ["notification"]`), popups are in its top right corner.

Settings: [NotificationConfig.json](NotificationConfig.json).

## Streams

Groups of popups, each in a place of its own. The first that matches takes a notification.

```json
{ "notification": { "streams": [
    { "name": "chat", "apps": ["discord", "twitch"], "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40, "y": 40 } },
    { "name": "rest" }
] } }
```

| Key | |
|---|---|
| `name` | Letters, digits and `-` |
| `apps` | Patterns for the app's name or desktop entry; none: any app |
| `urgency` | Of `"low"`, `"normal"`, `"critical"`; none: any |
| `where` | `screen` (none: the one you're on), `corner`, and `x` and `y` in pixels from it; none: under the bell |
| `overlay` | `true`: over fullscreen windows too |
| `captured` | `true`: screenshots and recordings show it; `false`: they don't. Without it: as `"captures"` in config.json says |

What none takes is under the bell.

## Commands

`ostrobar-rs notification <command>`: `toggle` (the list), `dnd`, `setDnd true|false`, `dndState` (`on` or `off`), `clear`, `open` (the
newest), `reply` (to the newest that takes one).

## Another notification server

Only one program gets the notifications. If another has them (mako, dunst, swaync), the bell is ⚠ and its card says which; when that
one ends, the bell takes over.

Needs the session's D-Bus; `wl-clipboard` for answers to Signal.
