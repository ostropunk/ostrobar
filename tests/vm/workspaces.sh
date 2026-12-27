# bash tests/vm/workspaces.sh: the workspaces, a tab each: a click and the wheel go there, a card shows the windows.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
at_end 'pkill -x kitty; go_to_workspace 1'
go_to_workspace() { timeout 5 hyprctl dispatch "hl.dsp.focus({ workspace = \"$1\" })" >/dev/null; sleep 0.8; }
current_workspace() { timeout 5 hyprctl -j activeworkspace | python3 -c 'import json, sys; print(json.load(sys.stdin)["name"])'; }
workspace_tabs() { ostrobar bar pills | python3 -c 'import json, sys; print(",".join(tab["tab"] for tab in json.load(sys.stdin) if tab["pill"] == "workspaces"))'; }
# The position of a workspace's tab, and whether its card is open
workspace_tab_center() { ostrobar bar pills | python3 -c 'import json, sys
tab = [tab for tab in json.load(sys.stdin) if tab["tab"] == sys.argv[1]][0]
print(int(tab["x"] + tab["width"] / 2), int(tab["y"] + tab["height"] / 2))' "$1"; }
workspace_card_state() { ostrobar bar pills | python3 -c 'import json, sys; print([tab["open"] for tab in json.load(sys.stdin) if tab["tab"] == sys.argv[1]][0])' "$1"; }
write_config <<<'{ "bar": { "left": ["workspaces"] }, "hoverPeek": true }'
pkill -x kitty; go_to_workspace 1
kitty --title Here >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --title Over", { workspace = "3 silent" })' >/dev/null; sleep 1.5
# One app that is only known by the class of its window, and one that nobody knows, which gets the theme's own icon
mkdir -p "$TEST_DIR/data/applications"
printf '[Desktop Entry]\nType=Application\nName=Classy\nExec=true\nIcon=kitty\nStartupWMClass=ByClass\n' >"$TEST_DIR/data/applications/other.desktop"
export XDG_DATA_HOME=$TEST_DIR/data
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --class byclass --title Classy", { workspace = "3 silent" })' >/dev/null; sleep 1
timeout 5 hyprctl eval 'hl.exec_cmd("kitty --class nobody --title Unknown", { workspace = "3 silent" })' >/dev/null; sleep 1
record_focus; start_bar

echo "== a tab each"
expect "1 and 3" "$(workspace_tabs)" "1,3"
expect "the tab says the workspace and that it's shown" "$(tab_text workspaces)" "button: Workspace 1, shown"
screenshot Virtual-1 workspaces

echo "== hovering, clicking"
move_cursor $(workspace_tab_center 3); sleep 1.5; expect "3's windows, on hovering" "$(workspace_card_state 3)" "peek"
screenshot Virtual-1 workspaces-peek
move_cursor $(workspace_tab_center 1); sleep 1.5; expect "none for the one that's shown" "$(workspace_card_state 1)" "None"
click $(workspace_tab_center 3); expect "a click goes there" "$(current_workspace)" 3
expect "and its card is gone" "$(workspace_card_state 3)" "None"
move_cursor 600 600; sleep 0.5

echo "== the wheel"
move_cursor $(workspace_tab_center 3); timeout 5 ydotool mousemove --wheel -x 0 -y 1 >/dev/null; sleep 1; expect "up: the one before" "$(current_workspace)" 1
timeout 5 ydotool mousemove --wheel -x 0 -y -1 >/dev/null; sleep 1; expect "down: the next" "$(current_workspace)" 3
timeout 5 ydotool mousemove --wheel -x 0 -y -1 >/dev/null; sleep 1; expect "not past the last" "$(current_workspace)" 3
move_cursor 600 600; sleep 0.5

echo "== a right click keeps it open"
click $(workspace_tab_center 1) 0xC1; sleep 1; expect "a right click on a workspace pins its card" "$(workspace_card_state 1)" "full"
screenshot Virtual-1 workspaces-pinned
move_focus_to Here $TAB >/dev/null; press_key $ENTER; sleep 1; expect "a window there, chosen" "$(current_workspace)" 1

echo "== the windows' pictures"
PICTURE_DIR=$XDG_RUNTIME_DIR/ostrobar/workspaces
picture_count() { ls "$PICTURE_DIR" 2>/dev/null | wc -l; }
# wait_for_pictures NUMBER: checks that there are that many pictures within 5 s
wait_for_pictures() { for _ in $(seq 50); do [ "$(picture_count)" = "$1" ] && break; sleep 0.1; done; picture_count; }
# open_window TITLE COLOUR WORKSPACE: opens a window, without moving the user there
open_window() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty -o background=$2 --title $1\", { workspace = \"$3 silent\" })" >/dev/null
    for _ in $(seq 50); do timeout 5 hyprctl -j clients | grep -q "\"$1\"" && break; sleep 0.1; done; }
# has_picture_of COLOUR: whether a picture has about that colour in its middle, apart from any text
has_picture_of() { for picture in "$PICTURE_DIR"/*.png; do magick "$picture" -gravity center -crop 40x40+0+0 +repage -scale 1x1 -format '%[fx:int(255*r)] %[fx:int(255*g)] %[fx:int(255*b)]\n' info:; done |
    awk -v color="$1" 'BEGIN { split(color, want, ",") } { if (($1-want[1])^2 + ($2-want[2])^2 + ($3-want[3])^2 < 300) is_close = 1 } END { print is_close + 0 }'; }
go_to_workspace 1; expect "there are no pictures before a card is pinned" "$(picture_count)" 0
open_window Orange '#ff8800' 3; sleep 0.5
click $(workspace_tab_center 3) 0xC1; expect "one of each window, as it opens" "$(wait_for_pictures 4)" 4
expect "for the user alone" "$(stat -c %a "$PICTURE_DIR")" 700
expect "they show the window" "$(has_picture_of 255,136,0)" 1
expect "none over 512 × 320" "$(magick identify -format '%w %h\n' "$PICTURE_DIR"/*.png | awk '{ print ($1 > 512 || $2 > 320) ? "too big" : "small" }' | sort -u)" small
sleep 0.5; screenshot Virtual-1 workspaces-pictures
open_window Blue '#0044ff' 3; expect "one that comes meanwhile" "$(wait_for_pictures 5)" 5
expect "it has drawn itself" "$(has_picture_of 0,68,255)" 1
sleep 0.5; screenshot Virtual-1 workspaces-pictures-five
pkill -f 'title Orange'; for _ in $(seq 50); do [ "$(has_picture_of 255,136,0)" = 0 ] && break; sleep 0.1; done
expect "one that goes" "$(has_picture_of 255,136,0) $(picture_count)" "0 4"
expect "the card is still open" "$(workspace_card_state 3)" "full"
expect "a tile, in words" "$(move_focus_to Blue $TAB)" "button: Blue"
press_key $ESC; expect "gone with the card" "$(wait_for_pictures 0)" 0
write_config <<<'{ "bar": { "left": [{ "workspaces": { "pictures": false } }] }, "hoverPeek": true }'
sleep 1.5; click $(workspace_tab_center 3) 0xC1; sleep 1.5; expect "\"pictures\": false: none" "$(workspace_card_state 3) $(picture_count)" "full 0"
press_key $ESC; move_cursor 600 600
write_config <<<'{ "bar": { "left": [{ "workspaces": { "windowList": false } }] }, "hoverPeek": true }'
sleep 1.5; move_cursor $(workspace_tab_center 3); sleep 1.5; expect "\"windowList\": false: nothing on hovering" "$(workspace_card_state 3)" "None"
click $(workspace_tab_center 3) 0xC1; expect "but pictures on a right click" "$(wait_for_pictures 4) $(workspace_card_state 3)" "4 full"
sleep 0.5; screenshot Virtual-1 workspaces-only-pictures
press_key $ESC; pkill -f 'title Blue'; move_cursor 600 600; sleep 1

echo "== gone with its last window"
pkill -f 'kitty --(title Over|class)'; sleep 1.5; expect "3 isn't there" "$(workspace_tabs)" "1"
finish
