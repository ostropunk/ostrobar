# Compositor adapters

`elements/Compositor.qml` says what the bar needs from the compositor; an adapter here does it
for one compositor. The bar loads the adapter for the compositor it runs under (by the
environment: `HYPRLAND_INSTANCE_SIGNATURE`, `NIRI_SOCKET`, `SWAYSOCK`) and none elsewhere.

## Adding one

1. `<Name>Adapter.qml` here: a `Scope` that takes the needs as required properties (today
   `stillLayers`, a list of layer namespaces) and does what its compositor has a way for.
   Re-apply whatever the compositor forgets (Hyprland drops runtime rules on a config reload).
   Say in the log, once, when it can't (`console.warn`): the bar works on without it.
2. One line in `Compositor.qml`: `LazyLoader { active: root.name === "<name>"; <Name>Adapter { … } }`.

## The needs, per compositor

| need | what it's for | Hyprland | niri |
|---|---|---|---|
| `stillLayers` | the bar's window grows when a card may open and shrinks after: no animation on that | layer rule `no_anim` (`hyprctl eval`) | no adapter yet: check whether niri animates a layer's resize; layer rules are in its config file (KDL) only, so an adapter would tell the user what to add |
| `reloaded()` (a signal) | the compositor read its config again: the bar's Hyprland binds (KeyMap) are synced against it | `configreloaded` event | its config-reloaded event, if it has one |

Other Hyprland-only code (workspaces, window title, keybinds, captures) still talks to Hyprland
directly; moving a piece here when it gets a second compositor keeps this the one place.
