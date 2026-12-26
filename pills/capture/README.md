# Screen capture (`capture`)

Takes screenshots, records the screen, saves the last few seconds, and streams live.

## On the bar

| You see | It means |
|---|---|
| A camera | Nothing is being recorded |
| A red dot, the time and ■ | You are recording. Press ■ to stop |
| LIVE and the time | You are streaming |
| ↺ | The last seconds are being kept, ready to save |
| An amber dot | Another app is recording or sharing your screen |
| A filter | Others see only the apps that you have chosen |

## Take a screenshot

| Key | What it captures |
|---|---|
| Print | An area that you choose |
| Shift+Print | A window |
| Ctrl+Print | The whole screen |

The picture is saved, and copied so that you can paste it. From the notification you can edit it or open its folder.

## Record the screen

1. Click the pill.
2. Choose an area or the whole screen.
3. Choose the sound: none, the computer's, or the computer's and your microphone.
4. Choose a countdown, if you want one.
5. Press the red **Record** button.

## Save what just happened

Turn on **Replay** in the card. The bar then keeps the last 30 seconds in memory. Press **Save** to write them to a file.

## Stream live

You can stream to Twitch, YouTube or another RTMP address. Type your stream key in the card. It is saved in your keyring and nowhere else. To remove it, send an
empty one.

While you stream, your stream key is in the computer's list of running programs. Other people who are logged in to the same computer could see it there.

## Leave the bar out of the picture

Under **Captures** in the card, you can hide the bar or the notification popups from pictures and recordings.
First install [the plugin](../../docs/reference/setup.md#what-others-may-see), which shows what is behind them. Without it, the area is black, or even the whole screen. Choose single pills and apps under ⚙ → **Captures**.

With **Show only the apps I choose**, others see only those apps and your wallpaper. The switch is there when the plugin is running.
[More about it](../../docs/reference/setup.md#show-only-the-apps-you-choose).

The card says what is hidden. While something is hidden, you choose the screen in the desktop's own window when you record, use Replay or stream. You can't record only an area then. The recorder reads an area straight from the screen, with everything that you have hidden.

## Shortcuts and commands

You can change the shortcuts above, and [add shortcuts](../../docs/reference/keys.md#shortcuts-anywhere-on-the-desktop) for recording, replay and streaming. There
are also [commands](../../docs/reference/commands.md#the-pills).

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "capture": { "countdownSeconds": 3 } }` instead of `"capture"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `shotFolder` | `""` | Where screenshots are saved. `""` is a Screenshots folder in your Pictures folder |
| `videoFolder` | `""` | Where recordings are saved. `""` is your Videos folder |
| `countdownSeconds` | `0` | Counts down this many seconds before a recording starts (up to 60). ■ cancels it |
| `replaySeconds` | `30` | How many seconds Replay keeps (5 to 3600) |
| `streamBitrate` | `6000` | The quality of a stream, in kbit/s. Twitch allows up to 6000, YouTube more |

## What it needs

- Hyprland, `grim`, `slurp`, `hyprpicker` and `wl-clipboard`
- `gpu-screen-recorder` and `pipewire`, for recordings and streams
- `libsecret` and a keyring, to save your stream key
- `libnotify`, for notifications
- `xdg-utils` and `xdg-user-dirs`, to open files and to find your Pictures and Videos folders
- `satty`, if you want to edit screenshots
