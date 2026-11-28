#!/usr/bin/env bash
# Record the ostrobar demo (demo.py) on the monitor at 0,0 (or $OSTROBAR_MONITOR) at 60 fps, at most 60 s.
#   devtools/demo/record.sh [output.mp4]      default: ostrobar-demo.mp4 on the desktop
# Needs gpu-screen-recorder and wtype. While it runs: do-not-disturb is on and the demo plays
# on an empty workspace (9). Afterwards your workspace, cursor and notifications are restored.
# Don't touch the mouse or keyboard while it records.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-"$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME")/ostrobar-demo.mp4"}
qs=(qs -p "$HOME/.config/quickshell/ostrobar" ipc call)
monitor=${OSTROBAR_MONITOR:-$(hyprctl -j monitors | python3 -I -c 'import json,sys; m=json.load(sys.stdin); print(next((x["name"] for x in m if x["x"]==0 and x["y"]==0), m[0]["name"]))')}
max=59.8

for c in gpu-screen-recorder wtype hyprctl; do
    command -v "$c" >/dev/null || { echo "missing: $c" >&2; exit 1; }
done

ws=$(hyprctl activeworkspace -j | python3 -c 'import json,sys; print(json.load(sys.stdin)["name"])')
read -r cx cy <<< "$(hyprctl cursorpos | tr -d ,)"
dnd_was=$(python3 -c 'import json,glob,sys; f=glob.glob(sys.argv[1]); print(json.load(open(f[0]))["dnd"] if f else False)' \
          "$HOME/.local/state/quickshell/by-shell/*/notifs.json")

restore() {
    [[ $dnd_was == False ]] && "${qs[@]}" notifs dnd >/dev/null || true
    hyprctl dispatch "hl.dsp.focus({ workspace = \"$ws\" })" >/dev/null
    hyprctl dispatch "hl.dsp.cursor.move({ x = $cx, y = $cy })" >/dev/null
}
trap restore EXIT

[[ $dnd_was == False ]] && "${qs[@]}" notifs dnd >/dev/null
hyprctl dispatch 'hl.dsp.focus({ workspace = "9" })' >/dev/null
sleep 1

gpu-screen-recorder -w "$monitor" -f 60 -k h264 -q very_high -o "$out" >/dev/null 2>&1 &
rec=$!
( sleep "$max"; kill -INT "$rec" 2>/dev/null ) & cap=$!
sleep 0.6
python3 -I "$here/demo.py" || echo "demo.py failed; the recording so far is kept" >&2
kill -INT "$rec" 2>/dev/null || true
wait "$rec" || true
kill "$cap" 2>/dev/null || true

echo "saved: $out"
