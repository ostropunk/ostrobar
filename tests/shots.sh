#!/bin/bash
# shots.sh <out dir>: the standard screenshot set of the bar, for comparing before and after a change.
#   - the bar on every monitor (bar-<screen>.png), at its top or bottom edge
#   - every card pill with a hover view on the main screen, hovered with real motion (hover-<name>.png)
#   - the views only a keybind opens (ipc-<name>.png): calendar, alarms, launcher, music, departures, mail
# Positions come from the bar itself (ipc call bar pills), so it works whatever the layout.
# Hands off the mouse while it runs (~1 min); the pointer ends in the middle of the main screen.
. "$(dirname "$0")/lib.sh"
OUT=${1:?usage: shots.sh <out dir>}; mkdir -p "$OUT"
SCR=$(main_screen); read -r SX SY SW SH < <(screen_geom "$SCR")
EDGE=$(bar_edge "$SCR")
# the part of the main screen where cards open: its top, or its bottom on a bottom bar
top() { local y=$SY; [ "$EDGE" = bottom ] && y=$(( SY + SH - 720 )); grim -g "$SX,$y ${SW}x720" "$OUT/$1.png"; }

rest; sleep 1
for s in $(hyprctl -j monitors | python3 -I -c 'import json,sys; print(" ".join(m["name"] for m in json.load(sys.stdin)))'); do
    read -r x y w h < <(screen_geom "$s"); [ "$(bar_edge "$s")" = bottom ] && y=$(( y + h - 40 ))
    grim -g "$x,$y ${w}x40" "$OUT/bar-$s.png"
done
for t in $(ipc bar pills | python3 -I -c '
import json, sys
seen = []
for s in json.load(sys.stdin):
    if s["screen"] == sys.argv[1] and s["peek"] and s["type"] not in seen: seen.append(s["type"])
print(" ".join(seen))' "$SCR"); do
    hover "$t" "$SCR" && sleep 1.4 && top "hover-$t"; rest; sleep 1.2
done
for v in "calendar open:calendar" "clock alarms:alarms" "launcher toggle:launcher" "music toggle:music" "departures toggle:departures" "mail toggle:mail"; do
    cmd=${v%%:*}; name=${v##*:}
    ipc $cmd >/dev/null; sleep 1.5; top "ipc-$name"; ipc $cmd >/dev/null; sleep 1.2
done
echo "$(ls "$OUT" | wc -l) shots in $OUT"
