# cava

The sound as bars in the theme's colours, while something plays on this computer. A phone's player that KDE Connect shows here doesn't count. With
`"reduceMotion"` there are none.

Put it beside the music, in the same box: `{ "player": ["musicClient", "cava", "music"] }`. Beside the track's card the bars are taller, and beside the
open player they're a strip down its side.

The sound is listened to by `cava`, with a config of its own in the bar's state folder; yours in `~/.config/cava` is left alone. It runs only while the
bars are seen. With several of these pills, `bars` and `framerate` are the first one's.

Needs `cava` and PipeWire. Settings: [CavaConfig.json](CavaConfig.json).
