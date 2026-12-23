# bash tests/vm/compositor.sh: the pills that follow the compositor (window title, submap) and the lock keys.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
KBD=$(grep -A5 'Name="AT Translated' /proc/bus/input/devices | grep -o 'event[0-9]*')
caps() { cat /sys/class/leds/input*::capslock/brightness | head -1; }
# Turns on the Caps Lock light on the keyboard itself, as the compositor does when the key is pressed. 0x11 is the code for a light
light() { sudo python3 -c 'import struct, sys
f = open(sys.argv[1], "wb", buffering=0)
f.write(struct.pack("llHHi", 0, 0, 0x11, 1, int(sys.argv[2])) + struct.pack("llHHi", 0, 0, 0, 0, 0))' /dev/input/$KBD $1; sleep 1.5; }
# Whether the compositor thinks that Caps Lock is on for that keyboard. unlock() turns it off by pressing the key
held() { timeout 5 hyprctl -j devices | python3 -c 'import json, sys; print([k["capsLock"] for k in json.load(sys.stdin)["keyboards"] if k["name"].startswith("at-")][0])'; }
unlock() { [ "$(held)" = True ] || return 0; sudo python3 -c 'import struct, sys, time
f = open(sys.argv[1], "wb", buffering=0)
for v in (0, 1, 0): f.write(struct.pack("llHHi", 0, 0, 1, 58, v) + struct.pack("llHHi", 0, 0, 0, 0, 0)); time.sleep(0.02)' /dev/input/$KBD; sleep 0.5; }
# Prints the keys that are pressed on that keyboard while this runs, such as "58 0" and "58 1"
hear() { sudo timeout 3 python3 -c 'import struct, sys
f = open(sys.argv[1], "rb", buffering=0)
while True:
    _, _, kind, code, value = struct.unpack("llHHi", f.read(24))
    if kind == 1: print(code, value, flush=True)' /dev/input/$KBD >"$T/heard" 2>/dev/null & sleep 0.5; }
trap 'end; pkill -x kitty; timeout 5 hyprctl dispatch "hl.dsp.submap(\"reset\")" >/dev/null; unlock; light 0
    sudo setfacl -x u:$USER /dev/input/$KBD; rm -rf "${T:?}"' EXIT
tab() { o bar navTo "$1" >/dev/null; sleep 0.6; on; key $ESC; }
config <<'C'
{ "bar": { "left": [{ "lockKey": { "key": "caps" } }, { "lockKey": { "key": "num" } }, "submap"], "center": ["windowTitle"] } }
C
unlock; light 0
listen; begin

echo "== the window title"
ok "none at first" "$(o bar pills | grep -c windowTitle)" 0
kitty --title "A test window" >/dev/null 2>&1 & sleep 2
ok "the active window's" "$(tab windowTitle)" "button: Window title: A test window"
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "7" })' >/dev/null; sleep 1
ok "not on an empty workspace" "$(o bar pills | grep -c windowTitle)" 0
shot Virtual-1 compositor-empty
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "1" })' >/dev/null; sleep 1
ok "back with it" "$(o bar pills | grep -c windowTitle)" 1

echo "== the submap"
timeout 5 hyprctl eval 'hl.define_submap("resize", function() hl.bind("escape", hl.dsp.submap("reset")) end)' >/dev/null
timeout 5 hyprctl dispatch 'hl.dsp.submap("resize")' >/dev/null; sleep 0.6
ok "its name" "$(o bar pills | grep -c submap)" 1
shot Virtual-1 compositor-submap
timeout 5 hyprctl dispatch 'hl.dsp.submap("reset")' >/dev/null; sleep 0.6
ok "gone again" "$(o bar pills | grep -c submap)" 0

echo "== the lock keys"
# Read the lights before any key is pressed, because the compositor sets them again each time.
caps2() { o bar navTo lockKey >/dev/null; sleep 0.6; on; key $ESC; }
ok "off" "$(caps2)" "button: Caps Lock, off"
ok "each its own key" "$(o bar navTo lockKey >/dev/null; sleep 0.6; key $RIGHT; on; key $ESC)" "button: Num Lock, off"
light 1; shot Virtual-1 compositor-caps; ok "a light read" "$(caps2)" "button: Caps Lock, on"
light 0; ok "and off again" "$(caps2)" "button: Caps Lock, off"
echo "== switched from the bar"
X=$(o bar pills | python3 -c 'import json, sys; t = [p for p in json.load(sys.stdin) if p["pill"] == "lockKey"][0]; print(int(t["x"] + t["width"] / 2), int(t["y"] + t["height"] / 2))')
hear; click $X; sleep 2.6; ok "not without the right to press it" "$(paste -sd, "$T/heard")" ""
sudo setfacl -m u:$USER:w /dev/input/$KBD; sleep 11
hear; click $X; sleep 2.6; ok "a click presses Caps Lock on the keyboard" "$(paste -sd, "$T/heard") $(held)" "58 1,58 0 True"
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
