# Music (`music`)

Shows what is playing, from any player: a music app, Spotify or a browser.

## Use it

- **Rest the cursor on the pill** to see the track and its cover.
- **Click the pill** to open the player.
- **Press ▶** on the pill, or click it with the middle button, to play or pause.
- **Use the media keys** on your keyboard. They work on the lock screen too.

If several players are open, the pill shows the one that is playing.

**With MPD** (a music player that runs in the background), you also see the queue and your playlists. Click a track to play it. Click a playlist to replace the
queue with it. ≡ hides and shows the lists.

## Shortcuts in the player

| Key | What it does |
|---|---|
| Space | Play or pause |
| ←, → | The previous or next track |
| Tab, ↑, ↓ | Move around in the player. ← and → then do so too |

You can [change them](../../docs/reference/keys.md), and there are [commands](../../docs/reference/commands.md#the-pills).

## Where to put it

The card looks best when it can grow out of the pill. Put the pill last in its box if the card opens to the right, or first if it opens to the
left:

```json
{ "player": ["musicClient", "music"] }
```

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "music": { "seekSeconds": 10 } }` instead of `"music"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `seekSeconds` | `5` | How many seconds ← and → move when the track's line is selected (1 to 60) |

## What it needs

- A player that supports MPRIS. Most do
- For MPD: `mpd` and `mpd-mpris`. The pill looks for it at `MPD_HOST` and `MPD_PORT`, or else on this computer
- `curl`, for covers from the internet
