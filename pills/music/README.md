# music

The playing track, from any player (MPRIS: MPD, Spotify, a browser), with its cover, a play button and how far it is. Its card grows out of the pill.

- **Hover**: the track's card.
- **Click**: the player. With MPD the queue and the playlists are beside the track; ≡ hides and shows them, and that's remembered. A click on a
  track plays it; on a playlist, it takes the queue's place.
- **▶ in the pill**, or **the middle button** on the pill or its card: play and pause.
- **Keys** in the player: Space plays and pauses, ← and → go to the track before and after. Tab, ↑ and ↓ move about in it; then ← and → do too.
- Put it last in a box whose card grows right, `{ "player": ["musicClient", "music"] }`, or first in one that grows left. Elsewhere its card is as the others'.

With several players: the one that plays, else MPD, else the first.

## Media keys

In `hyprland.lua`:

```lua
hl.bind("XF86AudioPlay",  hl.dsp.exec_cmd("ostrobar-rs music playPause"), { locked = true })
hl.bind("XF86AudioPause", hl.dsp.exec_cmd("ostrobar-rs music playPause"), { locked = true })
hl.bind("XF86AudioNext",  hl.dsp.exec_cmd("ostrobar-rs music next"),      { locked = true })
hl.bind("XF86AudioPrev",  hl.dsp.exec_cmd("ostrobar-rs music previous"),  { locked = true })
```

## Needs

A player with MPRIS. MPD has that from `mpd-mpris`; its queue and playlists are read from MPD itself, at `MPD_HOST` and `MPD_PORT`, else `localhost`
and 6600. A cover on the web is fetched with `curl`, from where the player says.

Settings: [MusicConfig.json](MusicConfig.json). Commands: [commands.md](../../docs/reference/commands.md).
