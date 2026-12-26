# Sound (`sound`)

Shows and changes the volume. A microphone next to the icon means that an app is recording from your microphone. The card says which app.

## Use it

- **Turn the wheel** on the pill to change the volume.
- **Click with the middle button** to mute.
- **Click the pill** to choose speakers and microphone, and to change the volume of each app.

The sliders stop at 100 %. With the wheel or the ← and → keys, you can go louder, up to the limit you set with `maxVolume`.

While the card is open, it listens to your microphone to show the level. Nothing is recorded.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "sound": { "maxVolume": 100 } }` instead of `"sound"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `step` | `5` | How much each step changes the volume, in % (1 to 25) |
| `maxVolume` | `150` | The loudest volume you can choose, in % (100 to 150) |
| `level` | `true` | Shows the volume in % next to the icon |
| `showChanges` | `true` | Shows the volume on the screen for a moment when the bar is hidden, such as behind a fullscreen window |

## What it needs

- `pipewire` and `wireplumber`
