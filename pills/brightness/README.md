# brightness

The screen's brightness and the keyboard's light, on a laptop; on a computer without them it
doesn't show. (An external monitor's own brightness, over DDC, isn't in it.)

## Using it

- **Scroll** on the pill: brighter or darker.
- **Hover**: a slider for the screen, and one for the keyboard's light when it has one.
- **The brightness keys**: bound to the commands below (the installer offers it), the level shows
  under the pill for a moment.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `osd` | `true` | where the bar can't be seen (a fullscreen window), a brightness key's change shows on the screen for a moment (the screen's or the keyboard light's, whichever changed) |

In your `config.json`: `{ "brightness": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `brightness up` / `down` | the screen a step brighter / darker |
| `brightness keyboardUp` / `keyboardDown` | the keyboard's light a step up / down |
| `brightness set <0–100>` | the screen at that % |
| `brightness get` | the levels |

In `hyprland.lua`:

```lua
local bar = "qs -p ~/.config/quickshell/ostrobar ipc call "
hl.bind("XF86MonBrightnessUp",   hl.dsp.exec_cmd(bar .. "brightness up"),           { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd(bar .. "brightness down"),         { locked = true, repeating = true })
hl.bind("XF86KbdBrightnessUp",   hl.dsp.exec_cmd(bar .. "brightness keyboardUp"),   { locked = true, repeating = true })
hl.bind("XF86KbdBrightnessDown", hl.dsp.exec_cmd(bar .. "brightness keyboardDown"), { locked = true, repeating = true })
```

## Requirements

<!-- generated: requirements -->
Packages (Arch): `brightnessctl`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
