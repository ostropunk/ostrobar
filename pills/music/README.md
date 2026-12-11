# music

The playing track, from any player (rmpc/MPD, Spotify, a browser), as a yellow pill with the cover, a play button and the progress. Its card grows out of the pill.

## Using it

- **Hover**: the track card.
- **Click**: the player, with the queue and playlists (MPD); the ≡ button by the controls hides or shows them (remembered). Other players (a browser, Spotify) have neither: the player is the track alone. Esc, or a click anywhere that isn't a button, closes it.
- **▶ in the pill**: play/pause without opening it. Middle-click: play/pause.
- **Keys**: Space play/pause, ←/→ previous/next.
- Put it last in a box that grows right (`["musicClient", "cava", "music"]`), or first in one that grows left; elsewhere it opens as a normal card.

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `music toggle` | the player |
| `music peek` | the track card |
| `music playPause` · `music next` · `music previous` | the same player the bar shows (good for the media keys); `playPause` answers `playing`, `paused` or `no player` |
| `music setPlaying true` / `false` | play / pause, whatever it was; answers as `playPause` |
| `music playState` | `playing`, `paused` or `no player`, changing nothing |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `rmpc`, `mpd`, `mpd-mpris`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

`Music.qml` reads MPRIS (and MPD for the queue). It polls only while a card is open. The pill uses the framework's `morph`: the card grows out of the pill, and the cover keeps its distance from the edges that stay put. Its own look is in `themes/` (PillTheme).
