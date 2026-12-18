# brightness

The screen's brightness and the keyboard's light, on a laptop. On a computer without them it isn't there. An external monitor's own brightness
isn't in it.

The wheel on the tab changes it. The card has a slider for each.

| Command | |
|---|---|
| `ostrobar-rs brightness up`, `down` | the screen, a step |
| `ostrobar-rs brightness keyboardUp`, `keyboardDown` | the keyboard's light, a step |
| `ostrobar-rs brightness set 40` | the screen, in % |
| `ostrobar-rs brightness get` | both |

For the brightness keys, in `hyprland.lua`:

```lua
hl.bind("XF86MonBrightnessUp",   hl.dsp.exec_cmd("ostrobar-rs brightness up"),           { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd("ostrobar-rs brightness down"),         { locked = true, repeating = true })
hl.bind("XF86KbdBrightnessUp",   hl.dsp.exec_cmd("ostrobar-rs brightness keyboardUp"),   { locked = true, repeating = true })
hl.bind("XF86KbdBrightnessDown", hl.dsp.exec_cmd("ostrobar-rs brightness keyboardDown"), { locked = true, repeating = true })
```

Takes `brightness` from other pills (a whole number, 1 to 100): the screen is set to it, and back when it's withdrawn. Turned on in
`"extras"`: `"brightness.screen"`.

Settings: [BrightnessConfig.json](BrightnessConfig.json). Needs `brightnessctl`.
