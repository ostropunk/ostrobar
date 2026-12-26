# Audio bars (`cava`)

Shows the sound as moving bars, while something plays on your computer.

## Use it

It looks best next to the music, in the same box. Write this in [your `bar`](../../docs/reference/config.md#the-pills-on-the-bar):

```json
{ "player": ["musicClient", "cava", "music"] }
```

There is nothing to click. The bars become taller when the music card is open.

They don't move for music on your phone, and aren't shown if you have turned on less motion.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "cava": { "bars": 16 } }` instead of `"cava"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `bars` | `12` | How many bars there are (2 to 64) |
| `framerate` | `30` | How many times a second they move (10 to 60) |
| `direction` | `"up"` | Where the bars grow: `"up"`, `"down"` or `"center"` |
| `hideFirst` | `true` | Hides this pill first when there is little room on the bar |

If you have several of these pills, all of them use `bars` and `framerate` from the first one.

## What it needs

- `cava` and `pipewire`

Your own settings for cava aren't used or changed.
