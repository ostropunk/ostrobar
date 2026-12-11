# capture

Screenshots, screen recordings, a replay buffer and live streaming. While it records: a red dot that breathes, and the time; while it's live: LIVE and the time; while the replay buffer runs: ↺. While another app records or shares the screen (OBS, a call, the browser, through Hyprland's portal): a still amber dot.

## Using it

- **Hover**: a screenshot of an area, a window or the screen; a recording of an area or the screen, with no sound, the desktop's, or the desktop's and the microphone; the last screenshot.
- **Captures**: "No bar in captures" and "No notifications in captures" (config `"captures"`, also in All settings → Captures), the capture plugin's state and an install button. While something is left out, a recording of the screen goes through the screen picker: the screen read directly always holds the bar.
- **Count-in**: none, 3, 5 or 10 seconds before a recording starts: config.json `"captures": { "countIn": 10 }` (any 0–60), or the chips in the card and in All settings → Captures, which write it there. A big number counts down in the middle of the screen, over everything, in the bar's font; clicks go through it, so you can get ready. It starts after the area is drawn or the screen is picked, so neither the count nor the picker is in the recording; the pill shows the count too. Super+Shift+R or a click on the pill cancels it. A screen reader hears "Recording starts in 10 seconds", each number, then "Recording started" (or "Count-in cancelled"), once, from the capture pill on that monitor; the pill's name says the count, or the recording and its time. With reduced motion the numbers don't pop.
- **While recording**: a red dot and the time; click to stop.
- **Replay**: turn the buffer on (Super+Alt+R, or the card) and the last `replaySeconds` (30) of the focused monitor are kept in memory all the time; Super+Alt+S (or **Save 30 s**) writes them into your videos folder, with a notification to open it. The sound is the one chosen for recordings. While captures leave the bar or its notifications out, it goes through the screen picker (once; later the choice is reused), so they stay out of the replays; otherwise it reads the focused monitor directly, bar and all.
- **Live**: Super+Alt+L (or **Go live**) streams the focused monitor, with the chosen sound, to Twitch, YouTube or any RTMP address, at `streamBitrate` (6000 kbit/s); again to end it. Where to stream is asked once by `python3 pills/capture/scripts/setup.py` (the installer offers it): the address and stream key are kept only in the Secret Service (KeePassXC, GNOME Keyring), never in a file. `setup.py --status` says the server (not the key), `--forget` takes it away. While captures leave the bar or its notifications out (config `"captures"`), the stream goes through the screen picker, as a recording of the screen does, so they stay out of it too (with the capture plugin); the picker asks once, and later streams reuse the choice: a screen, a window or a region. Otherwise it reads the focused monitor directly. While it's live the address is in the recorder's arguments, which other users of the same computer could see in its process list.
- Screenshots are copied and saved, with a notification to edit them (satty) or open the folder.
- Keys to bind (commands below): Print for an area, Shift+Print a window, Ctrl+Print the screen, Super+Shift+R to start or stop a recording, Super+Alt+R the replay buffer on or off, Super+Alt+S to save it, Super+Alt+L to go live or end. Bound to `scripts/capture.sh` as a fallback, they work without the bar too:

  ```lua
  local capture = "~/.config/quickshell/ostrobar/pills/capture/scripts/capture.sh"
  local function cap(ipc, fallback)
      return hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call capture " .. ipc .. " || sh " .. capture .. " " .. fallback)
  end
  hl.bind(mainMod .. " + ALT + R", cap("replay", "replay toggle 30 desktop"))
  hl.bind(mainMod .. " + ALT + S", cap("save", "replay save"))
  hl.bind(mainMod .. " + ALT + L", cap("stream", "stream toggle desktop"))
  ```

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `shotFolder` | `""` | "" = your Pictures folder / "Screenshots" in the bar's language |
| `videoFolder` | `""` | "" = your Videos folder |
| `replaySeconds` | `30` | the replay buffer (Super+Alt+R on, Super+Alt+S saves): how many seconds it keeps |
| `streamBitrate` | `6000` | live streaming (Super+Alt+L): its bitrate, kbit/s (Twitch takes up to 6000, YouTube more) |

In your `config.json`: `{ "capture": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `capture toggle` | the card |
| `capture shot area\|window\|screen` | a screenshot |
| `capture record` | start a recording, or stop it |
| `capture stop` | stop the recording |
| `capture replay` | the replay buffer on ⇄ off; answers `on` or `off` (what was asked: the recorder starts a moment later) |
| `capture setReplay true` / `false` | the replay buffer on / off, whatever it was; answers `on` or `off` |
| `capture replayState` | `on` or `off`, changing nothing |
| `capture save` | save the replay buffer's last seconds |
| `capture stream` | go live ⇄ end the stream; answers `on` or `off` |
| `capture setStream true` / `false` | live / ended, whatever it was; answers `on` or `off` |
| `capture streamState` | `on` or `off`, changing nothing |

The card shows the last screenshot while its file is there; moved or deleted, it isn't shown. Below it,
**Send to** offers what takes a picture: *Copy* (the picture itself), the phone, and with Snaps (a
picture viewer) installed a *Snaps album* (Snaps asks which album and moves the shot into its library).

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprshot`, `grim`, `slurp`, `hyprpicker`, `wl-clipboard`, `gpu-screen-recorder`, `jq`, `libnotify`, `xdg-user-dirs`, `xdg-utils`.

Set-up: `python3 pills/capture/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

Optional: `satty`, for editing a screenshot from its notification.

## How it works

`scripts/capture.sh`: hyprshot (`-z` freezes the screen while you pick an area). A recording is gpu-screen-recorder at 60 fps, run as the user unit `ostrobar-recording`, so restarting the bar doesn't end it; `$XDG_RUNTIME_DIR/ostrobar-recording.json` exists while it runs, and stopping sends SIGINT. `capture.sh rec start portal …` records through the system's screen picker (xdg-desktop-portal: a screen, a window, a region) instead of reading the screen directly, so layers kept out of captures (`no_screen_share`) stay out; gpu-screen-recorder waits in replay mode while you pick and the file starts half a second after the picture flows (`gsr-cli … start-replay-recording`), so the picker isn't in it. Cancel in the picker: nothing is recorded. The replay buffer is gpu-screen-recorder `-r <seconds> -replay-storage ram` (through `-w portal` as the stream, while captures leave something out) as the unit `ostrobar-replay` (`gsr-cli … save-replay` saves it), live streaming `-c flv -bm cbr -q <kbps> -o rtmp…` as `ostrobar-stream` (`-w portal -restore-portal-session yes` while captures leave something out: live once the picture flows, a cancelled pick ends it quietly); each has its state file in `$XDG_RUNTIME_DIR` while it runs, and falls back to the CPU encoder where the GPU has none.
