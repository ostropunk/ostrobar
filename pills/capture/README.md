# capture

Screenshots, recordings, the last seconds saved, and live streaming.

On the bar it's a camera. While it records: a red dot that breathes, and the time; a click stops it. While it's live: LIVE and the time. While the replay buffer is on: ↺. An amber
dot means that another app records or shares the screen.

**A screenshot** is of an area, a window or the screen. It's copied and saved, with a notification to edit it (with `satty`) or open its folder. The last one is in the card,
to open or send on.

**A recording** is of an area or the screen, with no sound, the desktop's, or that and the microphone's. With a count-in the seconds are counted down, large in the middle of
the screen, before it starts; a click on the pill cancels it. A recording goes on if the bar starts again.

**Replay** keeps the last seconds of the screen in memory. Save writes them to a file.

**Live** streams the screen to Twitch, YouTube or another RTMP address. Its key is typed in the card and kept in the keyring only. An empty one removes it. While it's live, other
users of the same computer could see the address in its list of processes.

**Captures** leaves the bar or its notifications out. Hyprland paints them black then; with the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture) what's
under them shows. Recordings of the screen, replays and streams then go through the desktop's screen picker.

Keys, in hyprland.lua:

```lua
hl.bind("Print", hl.dsp.exec_cmd("ostrobar-rs capture shot area"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd("ostrobar-rs capture shot window"))
hl.bind("CTRL + Print", hl.dsp.exec_cmd("ostrobar-rs capture shot screen"))
hl.bind("SUPER + SHIFT + R", hl.dsp.exec_cmd("ostrobar-rs capture record"))
hl.bind("SUPER + ALT + R", hl.dsp.exec_cmd("ostrobar-rs capture replay"))
hl.bind("SUPER + ALT + S", hl.dsp.exec_cmd("ostrobar-rs capture save"))
hl.bind("SUPER + ALT + L", hl.dsp.exec_cmd("ostrobar-rs capture stream"))
```

Settings: [CaptureConfig.json](CaptureConfig.json). Commands: [commands.md](../../docs/reference/commands.md).

Needs Hyprland, `hyprshot`, `slurp`, `wl-clipboard` and `gpu-screen-recorder`.
