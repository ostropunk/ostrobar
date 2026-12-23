# bash tests/vm/held.sh: a pinned card keeps the keyboard when a window opens elsewhere, and gives it up when the user goes
# elsewhere or another layer (a launcher) takes it. Needs Quickshell, for the layer.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; pkill -x kitty; pkill -x qs; rm -rf "${T:?}"' EXIT
do_() { timeout 5 hyprctl dispatch "$1" >/dev/null; }
# is WHAT COMMAND…: waits up to 3 s until COMMAND prints WHAT, and prints what it said last
is() { want=$1; shift; for _ in $(seq 30); do got=$("$@"); [ "$got" = "$want" ] && break; sleep 0.1; done; echo "$got"; }
there() { timeout 5 hyprctl -j clients | grep -c "\"title\": \"$1\""; }
layer() { timeout 5 hyprctl layers | grep -c 'namespace: quickshell'; }
# opens TITLE WORKSPACE: opens a window there
opens() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty --title $1\", { workspace = \"$2\" })" >/dev/null; is 1 there "$1" >/dev/null; }
pin() { point 600 600; click $middle 0xC0; [ "$(is '"open":"full"' open)" = '"open":"full"' ] || { echo "FAIL pinned"; BAD=$((BAD + 1)); }; point $inside; }
mkdir -p "$T/layer" "$T/config/ostrobar/pills"; cp -r "$REPO/tests/vm/recorded" "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial
cat >"$T/layer/shell.qml" <<'Q'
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
pkill -x kitty; do_ 'hl.dsp.focus({ workspace = "1" })'
opens Base "1 silent"; opens Other "1 silent"; do_ 'hl.dsp.focus({ window = "title:Base" })'
config <<<'{ "bar": { "left": [{ "recorded": { "play": "list" } }] } }'
begin
read -r middle inside < <(o bar pills | python3 -c 'import json, sys
t = json.load(sys.stdin)[0]; x, y = int(t["x"] + t["width"] / 2), int(t["y"] + t["height"] / 2)
print(f"{x},{y} {x},{y + 60}")'); middle=${middle/,/ } inside=${inside/,/ }

echo "== a window that opens elsewhere"
pin; opens Silent "3 silent"; sleep 0.5; ok "the card stays" "$(open)" '"open":"full"'
opens Again "3 silent"; sleep 0.5; ok "and again" "$(open)" '"open":"full"'
pkill -f "title Again"; is 0 there Again >/dev/null; sleep 0.3; ok "one closes there" "$(open)" '"open":"full"'
point 600 600; key $ESC; ok "it has the keyboard: Esc closes it" "$(is '' open)" ""

echo "== the user goes elsewhere"
pin; do_ 'hl.dsp.focus({ window = "title:Other" })'; ok "to another window" "$(is '' open)" ""
pin; do_ 'hl.dsp.focus({ window = "title:Other" })'; ok "to the one they were on" "$(is '' open)" ""
pin; do_ 'hl.dsp.focus({ workspace = "4" })'; ok "to another workspace" "$(is '' open)" ""
do_ 'hl.dsp.focus({ workspace = "1" })'
pin; click 900 600; ok "a click elsewhere" "$(is '' open)" ""

echo "== a launcher, or the like"
pin; qs -p "$T/layer" >"$T/typed" 2>&1 & is 1 layer >/dev/null; ok "the card closes" "$(is '' open)" ""
key 30; ok "what's typed goes to the launcher" "$(is 1 grep -c 'typed 65' "$T/typed")" 1
opens Late "3 silent"; sleep 0.3; key 48; ok "a window that opens then changes nothing" "$(is 1 grep -c 'typed 66' "$T/typed") $(open)" "1 "
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
