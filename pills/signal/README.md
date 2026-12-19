# signal

A click shows Signal, or hides it again, with how many messages are unread. It lives on a special workspace of its own; while it has no window, the click starts it there. The
button has a background while Signal is shown on that screen, and its icon is faint while it has no window.

With `"signal.notices"` turned on, Signal's messages are left out of the notifications' list: they're counted here. Their popups still show. That goes for the phone's Signal
through KDE Connect too.

To leave the workspace out of the workspaces pill: `{ "workspaces": { "hidden": ["special:signal"] } }`.

If Signal keeps running without a window (its tray icon), a window rule puts the next one in its place. In hyprland.lua:

```lua
hl.window_rule({ match = { class = "^signal$" }, workspace = "special:signal silent" })
```

Settings: [SignalConfig.json](SignalConfig.json).

Needs a compositor the bar knows: Hyprland. And `signal-desktop`.
