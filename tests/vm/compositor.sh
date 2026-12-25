# bash tests/vm/compositor.sh: the pills that follow the compositor (window title, submap) and the lock keys.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
KEYBOARD_EVENT=$(grep -A5 'Name="AT Translated' /proc/bus/input/devices | grep -o 'event[0-9]*')
caps_light_state() { cat /sys/class/leds/input*::capslock/brightness | head -1; }
# Turns on the Caps Lock light on the keyboard itself, as the compositor does when the key is pressed. 0x11 is the code for a light
set_caps_light() { sudo python3 -c 'import struct, sys
device = open(sys.argv[1], "wb", buffering=0)
device.write(struct.pack("llHHi", 0, 0, 0x11, 1, int(sys.argv[2])) + struct.pack("llHHi", 0, 0, 0, 0, 0))' /dev/input/$KEYBOARD_EVENT $1; sleep 1.5; }
# Whether the compositor thinks that Caps Lock is on for that keyboard. turn_caps_off turns it off by pressing the key
is_caps_on() { timeout 5 hyprctl -j devices | python3 -c 'import json, sys; print([keyboard["capsLock"] for keyboard in json.load(sys.stdin)["keyboards"] if keyboard["name"].startswith("at-")][0])'; }
turn_caps_off() { [ "$(is_caps_on)" = True ] || return 0; sudo python3 -c 'import struct, sys, time
device = open(sys.argv[1], "wb", buffering=0)
for value in (0, 1, 0): device.write(struct.pack("llHHi", 0, 0, 1, 58, value) + struct.pack("llHHi", 0, 0, 0, 0, 0)); time.sleep(0.02)' /dev/input/$KEYBOARD_EVENT; sleep 0.5; }
# Prints the keys that are pressed on that keyboard while this runs, such as "58 0" and "58 1"
record_keys() { sudo timeout 3 python3 -c 'import struct, sys
device = open(sys.argv[1], "rb", buffering=0)
while True:
    _, _, kind, code, value = struct.unpack("llHHi", device.read(24))
    if kind == 1: print(code, value, flush=True)' /dev/input/$KEYBOARD_EVENT >"$TEST_DIR/heard" 2>/dev/null & sleep 0.5; }
trap 'stop_bar; pkill -x kitty; timeout 5 hyprctl dispatch "hl.dsp.submap(\"reset\")" >/dev/null; turn_caps_off; set_caps_light 0
    sudo setfacl -x u:$USER /dev/input/$KEYBOARD_EVENT; rm -rf "${TEST_DIR:?}"' EXIT
write_config <<'C'
{ "bar": { "left": [{ "lockKey": { "key": "caps" } }, { "lockKey": { "key": "num" } }, "submap"], "center": ["windowTitle"] } }
C
turn_caps_off; set_caps_light 0
record_focus; start_bar

echo "== the window title"
expect "none at first" "$(ostrobar bar pills | grep -c windowTitle)" 0
kitty --title "A test window" >/dev/null 2>&1 & sleep 2
expect "the active window's" "$(tab_text windowTitle)" "button: Window title: A test window"
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "7" })' >/dev/null; sleep 1
expect "not on an empty workspace" "$(ostrobar bar pills | grep -c windowTitle)" 0
screenshot Virtual-1 compositor-empty
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "1" })' >/dev/null; sleep 1
expect "back with it" "$(ostrobar bar pills | grep -c windowTitle)" 1

echo "== the submap"
timeout 5 hyprctl eval 'hl.define_submap("resize", function() hl.bind("escape", hl.dsp.submap("reset")) end)' >/dev/null
timeout 5 hyprctl dispatch 'hl.dsp.submap("resize")' >/dev/null; sleep 0.6
expect "the pill is on the bar while a submap is active" "$(ostrobar bar pills | grep -c submap)" 1
# Esc, which leaves the bar, is a key of the submap, so it is pressed afterwards.
ostrobar bar navTo submap >/dev/null; sleep 0.6; expect "and says its name" "$(focused | grep -c 'resize$')" 1
screenshot Virtual-1 compositor-submap
timeout 5 hyprctl dispatch 'hl.dsp.submap("reset")' >/dev/null; sleep 0.6; press_key $ESC
expect "the pill leaves the bar when the submap ends" "$(ostrobar bar pills | grep -c submap)" 0

echo "== the lock keys"
# Read the lights before any key is pressed, because the compositor sets them again each time.
expect "the Caps Lock pill says off at the start" "$(tab_text lockKey)" "button: Caps Lock, off"
expect "each its own key" "$(ostrobar bar navTo lockKey >/dev/null; sleep 0.6; press_key $RIGHT; focused; press_key $ESC)" "button: Num Lock, off"
set_caps_light 1; screenshot Virtual-1 compositor-caps; expect "a light read" "$(tab_text lockKey)" "button: Caps Lock, on"
set_caps_light 0; expect "and off again" "$(tab_text lockKey)" "button: Caps Lock, off"
echo "== switched from the bar"
LOCK_KEY_POINT=$(tab_center lockKey)
record_keys; click $LOCK_KEY_POINT; sleep 2.6; expect "not without the right to press it" "$(paste -sd, "$TEST_DIR/heard")" ""
sudo setfacl -m u:$USER:w /dev/input/$KEYBOARD_EVENT; sleep 11
record_keys; click $LOCK_KEY_POINT; sleep 2.6; expect "a click presses Caps Lock on the keyboard" "$(paste -sd, "$TEST_DIR/heard") $(is_caps_on)" "58 1,58 0 True"
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
