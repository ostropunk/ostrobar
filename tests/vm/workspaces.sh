# bash tests/vm/workspaces.sh: the workspaces, a tab each: a click and the wheel go there, a card shows the windows.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; pkill -x kitty; go 1; rm -rf "${T:?}"' EXIT
go() { timeout 5 hyprctl dispatch "hl.dsp.focus({ workspace = \"$1\" })" >/dev/null; sleep 0.8; }
here() { timeout 5 hyprctl -j activeworkspace | python3 -c 'import json, sys; print(json.load(sys.stdin)["name"])'; }
tabs() { o bar pills | python3 -c 'import json, sys; print(",".join(p["tab"] for p in json.load(sys.stdin) if p["pill"] == "workspaces"))'; }
# where a workspace's tab is, and whether its card is open
at() { o bar pills | python3 -c 'import json, sys
t = [p for p in json.load(sys.stdin) if p["tab"] == sys.argv[1]][0]
print(int(t["x"] + t["width"] / 2), int(t["y"] + t["height"] / 2))' "$1"; }
open_on() { o bar pills | python3 -c 'import json, sys; print([p["open"] for p in json.load(sys.stdin) if p["tab"] == sys.argv[1]][0])' "$1"; }
config <<<'{ "bar": { "left": ["workspaces"] }, "hoverPeek": true }'
pkill -x kitty; go 1
kitty --title Here >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --title Over", { workspace = "3 silent" })' >/dev/null; sleep 1.5
# an app known only by its window class, and one nobody knows: the theme's own icon
mkdir -p "$T/data/applications"
printf '[Desktop Entry]\nType=Application\nName=Classy\nExec=true\nIcon=kitty\nStartupWMClass=ByClass\n' >"$T/data/applications/other.desktop"
export XDG_DATA_HOME=$T/data
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --class byclass --title Classy", { workspace = "3 silent" })' >/dev/null; sleep 1
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --class nobody --title Unknown", { workspace = "3 silent" })' >/dev/null; sleep 1
listen; begin

echo "== a tab each"
ok "1 and 3" "$(tabs)" "1,3"
ok "in words" "$(o bar navTo workspaces >/dev/null; sleep 0.6; on; key $ESC)" "button: Workspace 1, shown"
shot Virtual-1 workspaces

echo "== hovering, clicking"
point $(at 3); sleep 1.5; ok "3's windows, on hovering" "$(open_on 3)" "peek"
shot Virtual-1 workspaces-peek
point $(at 1); sleep 1.5; ok "none for the one that's shown" "$(open_on 1)" "None"
click $(at 3); ok "a click goes there" "$(here)" 3
ok "and its card is gone" "$(open_on 3)" "None"
point 600 600; sleep 0.5

echo "== the wheel"
point $(at 3); timeout 5 ydotool mousemove --wheel -x 0 -y 1 >/dev/null; sleep 1; ok "up: the one before" "$(here)" 1
timeout 5 ydotool mousemove --wheel -x 0 -y -1 >/dev/null; sleep 1; ok "down: the next" "$(here)" 3
timeout 5 ydotool mousemove --wheel -x 0 -y -1 >/dev/null; sleep 1; ok "not past the last" "$(here)" 3
point 600 600; sleep 0.5

echo "== a right click keeps it open"
click $(at 1) 0xC1; sleep 1; ok "pinned" "$(open_on 1)" "full"
shot Virtual-1 workspaces-pinned
reach Here $TAB >/dev/null; key $ENTER; sleep 1; ok "a window there, chosen" "$(here)" 1

echo "== the windows' pictures"
K=$XDG_RUNTIME_DIR/ostrobar-rs/workspaces
pictures() { ls "$K" 2>/dev/null | wc -l; }
# there NUMBER: that many pictures, within 5 s
there() { for _ in $(seq 50); do [ "$(pictures)" = "$1" ] && break; sleep 0.1; done; pictures; }
# opens TITLE COLOUR WORKSPACE, beside the user
opens() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty -o background=$2 --title $1\", { workspace = \"$3 silent\" })" >/dev/null
    for _ in $(seq 50); do timeout 5 hyprctl -j clients | grep -q "\"$1\"" && break; sleep 0.1; done; }
# seen COLOUR: a picture has that in its middle, or nearly (its text aside)
seen() { for one in "$K"/*.png; do magick "$one" -gravity center -crop 40x40+0+0 +repage -scale 1x1 -format '%[fx:int(255*r)] %[fx:int(255*g)] %[fx:int(255*b)]\n' info:; done |
    awk -v c="$1" 'BEGIN { split(c, want, ",") } { if (($1-want[1])^2 + ($2-want[2])^2 + ($3-want[3])^2 < 300) n = 1 } END { print n + 0 }'; }
go 1; ok "none before" "$(pictures)" 0
opens Orange '#ff8800' 3; opens Blue '#0044ff' 4; sleep 0.5
click $(at 3) 0xC1; ok "one of each window, as it opens" "$(there 4)" 4
ok "for the user alone" "$(stat -c %a "$K")" 700
ok "they show the window" "$(seen 255,136,0)" 1
ok "none over 512 × 320" "$(magick identify -format '%w %h\n' "$K"/*.png | awk '$1 > 512 || $2 > 320' | wc -l)" 0
sleep 0.5; shot Virtual-1 workspaces-pictures
# (moved there: one opened there by itself makes Hyprland take the keyboard, and the card closes)
timeout 5 hyprctl dispatch 'hl.dsp.window.move({ workspace = "3", follow = false, window = "title:Blue" })'
ok "one that comes meanwhile" "$(there 5)" 5
ok "it has drawn itself" "$(seen 0,68,255)" 1
sleep 0.5; shot Virtual-1 workspaces-pictures-five
pkill -f 'title Orange'; for _ in $(seq 50); do [ "$(seen 255,136,0)" = 0 ] && break; sleep 0.1; done
ok "one that goes" "$(seen 255,136,0) $(pictures)" "0 4"
ok "the card is still open" "$(open_on 3)" "full"
ok "a tile, in words" "$(reach Blue $TAB)" "button: Blue"
key $ESC; ok "gone with the card" "$(there 0)" 0
config <<<'{ "bar": { "left": [{ "workspaces": { "thumbnails": false } }] }, "hoverPeek": true }'
sleep 1.5; click $(at 3) 0xC1; sleep 1.5; ok "\"thumbnails\": false: none" "$(open_on 3) $(pictures)" "full 0"
key $ESC; pkill -f 'title Blue'; point 600 600; sleep 1

echo "== gone with its last window"
pkill -f 'kitty --(title Over|class)'; sleep 1.5; ok "3 isn't there" "$(tabs)" "1"
grep -iE 'warn|error|panick|picture' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
