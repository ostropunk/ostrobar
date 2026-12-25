# bash tests/vm/tray.sh: apps with tray icons: their tabs, clicks and menus.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID $APP_PIDS 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
APP_PIDS=""; start_app() { : >"$TEST_DIR/$1.more"; python3 "$REPO/tests/vm/trayapp.py" "$1" "$2" "$TEST_DIR/$1.more" >>"$TEST_DIR/$1" 2>"$TEST_DIR/$1.err" & APP_PIDS="$APP_PIDS $!"; }
take_app_events() { sleep 0.5; paste -sd';' "$TEST_DIR/$1"; : >"$TEST_DIR/$1"; }
tray_tab_count() { ostrobar bar pills | python3 -c 'import json, sys; print(sum(tab["pill"] == "tray" for tab in json.load(sys.stdin)))'; }
tray_tab_x() { ostrobar bar pills | python3 -c 'import json, sys; tabs = [tab for tab in json.load(sys.stdin) if tab["pill"] == "tray"]; print(round(tabs[int(sys.argv[1])]["x"] + tabs[int(sys.argv[1])]["width"] / 2))' $1; }
write_config <<<'{ "bar": { "left": ["tray"], "right": ["clock"] }, "hoverPeek": true }'
start_app early '{"IconName": "kitty"}'; record_focus; start_bar

echo "== they come"
expect "one that was there before the bar" "$(wait_until tray_tab_count 1)" 1
start_app pixels '{"ToolTip": "Pixels, 3 new"}'; expect "one that comes" "$(wait_until tray_tab_count 2)" 2
start_app only '{"ItemIsMenu": true, "IconName": "no-such-icon", "Status": "Passive"}'; expect "a third app gets a tab too" "$(wait_until tray_tab_count 3)" 3
start_app blueman '{}'; start_app bare '{"Menu": "/NO_DBUSMENU", "IconName": "kitty"}'; expect "not a hidden one" "$(wait_until tray_tab_count 4)" 4; sleep 0.5; expect "half a second later there are still only four tabs" "$(tray_tab_count)" 4; screenshot Virtual-1 tray

echo "== clicks"
TAB_X=$(tray_tab_x 1); move_cursor $TAB_X 17; sleep 0.8; expect "hovering opens nothing" "$(card_state)" ""
click $TAB_X 17; expect "a left click activates the app, and opens no card" "$(take_app_events pixels) $(card_state)" "activate "; click $TAB_X 17 0xC2; expect "a middle click does the app's second action, and opens no card" "$(take_app_events pixels) $(card_state)" "second "
click $TAB_X 17 0xC1; sleep 0.6; expect "right: the menu" "$(take_app_events pixels) $(card_state)" 'opened 0 "open":"full"'; screenshot Virtual-1 tray-menu
click $TAB_X 17 0xC1; expect "right again: closed" "$(take_app_events pixels) $(card_state)" "closed 0 "
click $(tray_tab_x 2) 17; expect "one that only has a menu: left opens it" "$(take_app_events only) $(card_state)" 'opened 0 "open":"full"'; press_key $ESC; take_app_events only >/dev/null
click $(tray_tab_x 3) 17 0xC1; expect "one without: right does nothing" "$(take_app_events bare) $(card_state)" " "

echo "== the menu, with the keyboard"
move_cursor 600 600; ostrobar bar navTo tray; press_key $RIGHT; expect "its name is the app's own words" "$(focused)" "button: Pixels, 3 new"; press_key $ENTER; expect "Enter opens it" "$(card_state) $(focused)" '"open":"full" button: Show window'
press_key $DOWN; expect "past the line" "$(focused)" "switch: Mute"; press_key $SPACE; expect "chosen, and closed" "$(take_app_events pixels) $(card_state)" "opened 0;clicked 3;closed 0 "
press_key $ENTER; move_focus_to More >/dev/null; expect "past the one that can't be used" "$(focused)" "button: More"; screenshot Virtual-1 tray-muted; press_key $SPACE; expect "Space on More opens its submenu" "$(take_app_events pixels)" "opened 0;opened 5"; echo "     the keyboard is on: $(focused)"; screenshot Virtual-1 tray-sub
move_focus_to Deep >/dev/null; press_key $ESC; expect "Esc: back, not closed" "$(take_app_events pixels) $(card_state)" 'closed 5 "open":"full"'; echo "     the keyboard is on: $(focused)"
move_focus_to More >/dev/null; press_key $SPACE; move_focus_to Deep >/dev/null; press_key 14; expect "Backspace goes back from the submenu, without closing the card" "$(take_app_events pixels) $(card_state)" 'opened 5;closed 5 "open":"full"'
move_focus_to More >/dev/null; press_key $SPACE; move_focus_to Deep >/dev/null; press_key $SPACE; expect "one in it" "$(take_app_events pixels) $(card_state)" "opened 5;clicked 6;closed 0 "; press_key $ESC
move_cursor 600 600; ostrobar bar navTo tray; press_key $RIGHT $RIGHT $RIGHT $ENTER; expect "one without a menu: Enter is its click" "$(take_app_events bare) $(card_state)" "activate "

echo "== they change, and go"
tray_picture_count() { ls "$XDG_RUNTIME_DIR/ostrobar/tray" 2>/dev/null | wc -l; }; pictures_before=$(tray_picture_count)
echo '{"IconName": "kitty", "ToolTip": "Other"}' >>"$TEST_DIR/pixels.more"; sleep 0.6; ostrobar bar navTo tray; press_key $RIGHT; expect "an app that changes its name gets the new one on the bar" "$(focused)" "button: Other"; press_key $ESC; screenshot Virtual-1 tray-other
expect "the picture that it had is deleted" "$((pictures_before - $(tray_picture_count)))" 1
echo null >>"$TEST_DIR/pixels.more"; expect "one that ends" "$(wait_until tray_tab_count 3)" 3
old_pid=$(pgrep -x ostrobar-tray); kill "$old_pid"; sleep 2; expect "the pill starts again: they're all back" "$(wait_until tray_tab_count 3) $([ "$(pgrep -x ostrobar-tray)" != "$old_pid" ] && pgrep -xc ostrobar-tray)" "3 1"

echo "== a light theme"
ostrobar theme set gruvbox/light >/dev/null; sleep 1; screenshot Virtual-1 tray-light
grep -iE 'warn|error|panick|tray' "$BAR_LOG" | sort | uniq -c | cut -c1-190 | head; cat "$TEST_DIR"/*.err | head
echo "$FAILED_COUNT failed"
