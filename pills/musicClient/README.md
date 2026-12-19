# musicClient

A click shows your music client, or hides it again. It lives on a special workspace of its own; while that's empty, the click starts it there.
The button has a background while the workspace is shown on that screen.

To leave the workspace out of the workspaces pill: `{ "workspaces": { "hidden": ["special:music"] } }`.

Settings: [MusicClientConfig.json](MusicClientConfig.json).

Needs a compositor the bar knows: Hyprland. As it's set: `kitty` and `rmpc`.
