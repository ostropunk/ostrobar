# Bind keys to the bar

The bar's own binds (Super+B, the launcher, the media and brightness keys, Print) are in your keys
file: change a key in `~/.config/ostrobar/keys.json`, part `"hyprland"`, and the bar binds it
([the bar's binds](../reference/keys.md#hyprland-the-bars-binds); `ostrobar keys hyprland` once, if
`hyprland.lua` doesn't load them yet). Any other [command](../reference/commands.md) can go on a key
in `hyprland.lua` yourself:

```lua
local bar = "qs -p ~/.config/quickshell/ostrobar ipc call "
hl.bind(mainMod .. " + B",     hl.dsp.exec_cmd(bar .. "bar nav"))           -- the keyboard to the bar
hl.bind(mainMod .. " + SPACE", hl.dsp.exec_cmd(bar .. "launcher toggle"))
hl.bind(mainMod .. " + M",     hl.dsp.exec_cmd(bar .. "music toggle"))
hl.bind("XF86AudioPlay",       hl.dsp.exec_cmd(bar .. "music playPause"), { locked = true })
hl.bind("XF86AudioNext",       hl.dsp.exec_cmd(bar .. "music next"),      { locked = true })
hl.bind("XF86AudioPrev",       hl.dsp.exec_cmd(bar .. "music previous"),  { locked = true })
hl.bind("XF86MonBrightnessUp", hl.dsp.exec_cmd(bar .. "brightness up"),   { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd(bar .. "brightness down"), { locked = true, repeating = true })
hl.bind("Print",               hl.dsp.exec_cmd(bar .. "capture shot area"))
```

A command acts on the bar of the focused monitor. The media keys through `music` control the same
player the bar shows.
