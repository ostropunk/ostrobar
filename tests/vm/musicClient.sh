# bash tests/vm/musicClient.sh: the button to the music client (a terminal here), on two screens.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; remove_screen BIG; pkill -f "^kitty --title Made-up"; rm -rf "${TEST_DIR:?}"' EXIT
client_screens() { timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(",".join(monitor["name"] for monitor in json.load(sys.stdin) if monitor["specialWorkspace"]["name"] == "special:tunes"))'; }
client_count() { timeout 5 hyprctl -j clients | grep -c '"title": "Made-up'; }
client_tab_center() { ostrobar bar pills | python3 -c 'import json, sys
tab = [tab for tab in json.load(sys.stdin) if tab["pill"] == "musicClient" and tab["screen"] == sys.argv[1]][0]
print(round(tab["x"] + tab["width"] / 2), round(tab["y"] + tab["height"] / 2))' "$1"; }
# The tab as it is drawn on a screen
tab_checksum() { grim -o "$1" "$TEST_DIR/look.png" && read -r x y <<<"$(client_tab_center "$1")" && magick "$TEST_DIR/look.png" -crop 38x24+$((x - 19))+$((y - 12)) +repage rgb:- | md5sum | cut -c1-8; }
write_config <<<'{ "bar": { "left": [{ "musicClient": { "workspace": "tunes", "command": "kitty --title \"Made-up music\"" } }] } }'
add_screen BIG 1920x1080@60 1280x0; start_bar
wait_until_true() { for _ in $(seq 60); do eval "$1" && return; sleep 0.1; done; echo "never: $1"; }
wait_until_true '[ "$(ostrobar bar pills | grep -o musicClient\",\"instance | wc -l)" = 2 ]'
# The first screen has moved to make room for the second.
read -r x y <<<"$(client_tab_center Virtual-1)"; FIRST_SCREEN_X=$(timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(next(monitor["x"] for monitor in json.load(sys.stdin) if monitor["name"] == "Virtual-1"))')
TAB_POINT="$((FIRST_SCREEN_X + x)) $y"; AWAY_POINT="$((FIRST_SCREEN_X + 600)) 600"; move_cursor $AWAY_POINT; PLAIN_TAB=$(tab_checksum Virtual-1)
click $TAB_POINT; expect "started by the first click" "$(wait_until client_count 1)" 1; expect "the first click shows the player's workspace on that screen" "$(wait_until client_screens Virtual-1)" Virtual-1
move_cursor $AWAY_POINT; expect "with a background there" "$([ "$(tab_checksum Virtual-1)" != "$PLAIN_TAB" ] && echo yes)" yes
expect "and not on the other screen" "$(tab_checksum BIG)" "$PLAIN_TAB"; screenshot Virtual-1 musicClient
click $TAB_POINT; expect "hidden by the next" "$(wait_until client_screens '')" ""; move_cursor $AWAY_POINT; expect "without it again" "$(wait_until 'tab_checksum Virtual-1' "$PLAIN_TAB")" "$PLAIN_TAB"
click $TAB_POINT; expect "the third click shows the player again" "$(wait_until client_screens Virtual-1)" Virtual-1; expect "still only one" "$(client_count)" 1
pkill -f '^kitty --title Made-up'; expect "the player's window has closed, before it is started with the keyboard" "$(wait_until client_count 0)" 0
record_focus; ostrobar bar navTo musicClient >/dev/null; expect "the button's name for a screen reader is Music player" "$(wait_until focused "button: Music player")" "button: Music player"
press_key $ENTER; expect "started with the keyboard" "$(wait_until client_count 1)" 1
grep -a 'WARN\|ERROR\|panicked\|CRITICAL\|didn.t do' "$BAR_LOG" | head -5; echo "$FAILED_COUNT failed"
