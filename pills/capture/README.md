# capture

Screenshots, recordings, the last seconds saved, and live streaming.

On the bar it's a camera. While it records: a red dot that breathes, the time and ■, which stops it (a click elsewhere opens the card). While it's live: LIVE and the time. While the replay buffer is on: ↺. An amber
dot means that another app records or shares the screen.

**A screenshot** is of an area, a window or the screen. It's copied and saved, with a notification to edit it (with `satty`) or open its folder. The last one is in the card,
to open or send on.

**A recording** is of an area or the screen, with no sound, the desktop's, or that and the microphone's: chosen in the card, then the red Record. With a count-in
the seconds are counted down, large in the middle of the screen, before it starts; ■ on the pill cancels it. A recording goes on if the bar starts again.

**Replay** keeps the last seconds of the screen in memory. Save writes them to a file.

**Live** streams the screen to Twitch, YouTube or another RTMP address. Its key is typed in the card and kept in the keyring only. An empty one removes it. While it's live, other
users of the same computer could see the address in its list of processes.

**Captures** leaves the bar or its notifications out. Hyprland paints them black then; with the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture) what's
under them shows. Recordings of the screen, replays and streams then go through the desktop's screen picker.

Print, Shift+Print and Ctrl+Print take a screenshot of an area, a window and the screen. Those and keys for the rest: [keys](../../docs/reference/keys.md#shortcuts-anywhere-on-the-desktop).

Settings: [CaptureConfig.json](CaptureConfig.json). Commands: [commands.md](../../docs/reference/commands.md).

Needs Hyprland, `hyprshot`, `slurp`, `wl-clipboard` and `gpu-screen-recorder`.
