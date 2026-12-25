# bash tests/vm/held.sh: a pinned card keeps the keyboard when a window opens elsewhere, and gives it up when the user goes
# elsewhere or another layer (a launcher) takes it. Needs Quickshell, for the layer.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; pkill -x kitty; pkill -x qs; rm -rf "${TEST_DIR:?}"' EXIT
dispatch() { timeout 5 hyprctl dispatch "$1" >/dev/null; }
# wait_for_output WHAT COMMAND…: waits up to 3 s until COMMAND prints WHAT, and prints what it said last
wait_for_output() { wanted=$1; shift; for _ in $(seq 30); do output=$("$@"); [ "$output" = "$wanted" ] && break; sleep 0.1; done; echo "$output"; }
window_count() { timeout 5 hyprctl -j clients | grep -c "\"title\": \"$1\""; }
launcher_layer_count() { timeout 5 hyprctl layers | grep -c 'namespace: quickshell'; }
# open_window TITLE WORKSPACE: opens a window there
open_window() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty --title $1\", { workspace = \"$2\" })" >/dev/null; wait_for_output 1 window_count "$1" >/dev/null; }
pin_card() { move_cursor 600 600; click $tab_point 0xC0; [ "$(wait_for_output '"open":"full"' card_state)" = '"open":"full"' ] || { echo "FAIL pinned"; FAILED_COUNT=$((FAILED_COUNT + 1)); }; move_cursor $card_point; }
mkdir -p "$TEST_DIR/layer" "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/recorded" "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/heard RECORDINGS=$REPO/recordings/trial
cat >"$TEST_DIR/layer/shell.qml" <<'Q'
import QtQuick
import Quickshell
import Quickshell.Wayland
PanelWindow {
    implicitWidth: 300; implicitHeight: 200
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
    TextInput { anchors.fill: parent; focus: true; Keys.onPressed: event => console.log("typed " + event.key) }
}
Q
pkill -x kitty; dispatch 'hl.dsp.focus({ workspace = "1" })'
open_window Base "1 silent"; open_window Other "1 silent"; dispatch 'hl.dsp.focus({ window = "title:Base" })'
write_config <<<'{ "bar": { "left": [{ "recorded": { "play": "list" } }] } }'
start_bar
read -r tab_point card_point < <(ostrobar bar pills | python3 -c 'import json, sys
tab = json.load(sys.stdin)[0]; x, y = int(tab["x"] + tab["width"] / 2), int(tab["y"] + tab["height"] / 2)
print(f"{x},{y} {x},{y + 60}")'); tab_point=${tab_point/,/ } card_point=${card_point/,/ }

echo "== a window that opens elsewhere"
pin_card; open_window Silent "3 silent"; sleep 0.5; expect "the card stays" "$(card_state)" '"open":"full"'
open_window Again "3 silent"; sleep 0.5; expect "the pinned card stays when a second window opens elsewhere" "$(card_state)" '"open":"full"'
pkill -f "title Again"; wait_for_output 0 window_count Again >/dev/null; sleep 0.3; expect "one closes there" "$(card_state)" '"open":"full"'
move_cursor 600 600; press_key $ESC; expect "it has the keyboard: Esc closes it" "$(wait_for_output '' card_state)" ""

echo "== the user goes elsewhere"
pin_card; dispatch 'hl.dsp.focus({ window = "title:Other" })'; expect "to another window" "$(wait_for_output '' card_state)" ""
pin_card; dispatch 'hl.dsp.focus({ window = "title:Other" })'; expect "to the one they were on" "$(wait_for_output '' card_state)" ""
pin_card; dispatch 'hl.dsp.focus({ workspace = "4" })'; expect "to another workspace" "$(wait_for_output '' card_state)" ""
dispatch 'hl.dsp.focus({ workspace = "1" })'
pin_card; click 900 600; expect "a click elsewhere" "$(wait_for_output '' card_state)" ""

echo "== a launcher, or the like"
pin_card; qs -p "$TEST_DIR/layer" >"$TEST_DIR/typed" 2>&1 & wait_for_output 1 launcher_layer_count >/dev/null; expect "the card closes" "$(wait_for_output '' card_state)" ""
press_key 30; expect "what's typed goes to the launcher" "$(wait_for_output 1 grep -c 'typed 65' "$TEST_DIR/typed")" 1
open_window Late "3 silent"; sleep 0.3; press_key 48; expect "a window that opens then changes nothing" "$(wait_for_output 1 grep -c 'typed 66' "$TEST_DIR/typed") $(card_state)" "1 "
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
