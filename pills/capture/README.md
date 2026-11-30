# capture

Screenshots and screen recordings. While it records: a red dot that breathes, and the time. While another app records or shares the screen (OBS, a call, the browser, through Hyprland's portal): a still amber dot.

## Using it

- **Hover**: a screenshot of an area, a window or the screen; a recording of an area or the screen, with no sound, the desktop's, or the desktop's and the microphone; the last screenshot.
- **Captures**: "No bar in captures" and "No notifications in captures" (config `"captures"`, also in All settings → Captures), the capture plugin's state and an install button. While something is left out, a recording of the screen goes through the screen picker: the screen read directly always holds the bar.
- **Count-in**: none, 3, 5 or 10 seconds before a recording starts: config.json `"captures": { "countIn": 10 }` (any 0–60), or the chips in the card and in All settings → Captures, which write it there. A big number counts down in the middle of the screen, over everything, in the bar's font; clicks go through it, so you can get ready. It starts after the area is drawn or the screen is picked, so neither the count nor the picker is in the recording; the pill shows the count too. Super+Shift+R or a click on the pill cancels it. A screen reader hears "Recording starts in 10 seconds", each number, then "Recording started" (or "Count-in cancelled"), once, from the capture pill on that monitor; the pill's name says the count, or the recording and its time. With reduced motion the numbers don't pop.
- **While recording**: a red dot and the time; click to stop.
- Screenshots are copied and saved, with a notification to edit them (satty) or open the folder.
- Keys to bind (commands below): Print for an area, Shift+Print a window, Ctrl+Print the screen, Super+Shift+R to start or stop a recording. Bound to `scripts/capture.sh` as a fallback, they work without the bar too.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `shotFolder` | `""` | "" = your Pictures folder / "Screenshots" in the bar's language |
| `videoFolder` | `""` | "" = your Videos folder |

In your `config.json`: `{ "capture": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `capture shot area\|window\|screen` | a screenshot |
| `capture record` | start a recording, or stop it |
| `capture stop` | stop the recording |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprshot`, `grim`, `slurp`, `hyprpicker`, `wl-clipboard`, `gpu-screen-recorder`, `jq`, `libnotify`, `xdg-user-dirs`, `xdg-utils`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

Optional: `satty`, for editing a screenshot from its notification.

## How it works

`scripts/capture.sh`: hyprshot (`-z` freezes the screen while you pick an area). A recording is gpu-screen-recorder at 60 fps, run as the user unit `ostrobar-recording`, so restarting the bar doesn't end it; `$XDG_RUNTIME_DIR/ostrobar-recording.json` exists while it runs, and stopping sends SIGINT. `capture.sh rec start portal …` records through the system's screen picker (xdg-desktop-portal: a screen, a window, a region) instead of reading the screen directly, so layers kept out of captures (`no_screen_share`) stay out; gpu-screen-recorder waits in replay mode while you pick and the file starts half a second after the picture flows (`gsr-cli … start-replay-recording`), so the picker isn't in it. Cancel in the picker: nothing is recorded.
