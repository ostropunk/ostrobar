# bash tests/vm/bluetooth.sh: the devices, with a bus and a BlueZ of its own: the computer's Bluetooth is left alone.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $BLUEZ_PID $BUS_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
{ read -r BUS_ADDRESS; read -r BUS_PID; } < <(dbus-daemon --session --fork --print-address --print-pid)
ADAPTER_INTERFACE=org.bluez.Adapter1 DEVICE_INTERFACE=org.bluez.Device1 BATTERY_INTERFACE=org.bluez.Battery1 ADAPTER_PATH=/org/bluez/hci0; : >"$TEST_DIR/changes"; : >"$TEST_DIR/requests"
device_json() { echo "{\"$DEVICE_INTERFACE\": {\"Alias\": \"$1\", \"Icon\": \"$2\", \"Paired\": $3, \"Bonded\": $3, \"Connected\": $4}${5:+, \"$BATTERY_INTERFACE\": {\"Percentage\": $5\}}}"; }
change_property() { echo "$1" >>"$TEST_DIR/changes"; sleep 0.8; }
take_requests() { paste -sd';' "$TEST_DIR/requests"; : >"$TEST_DIR/requests"; }
# wait_for_focus PATTERN: checks that the keyboard is on something called PATTERN within 3 s
wait_for_focus() { for _ in $(seq 30); do [ "$(focused)" = "$1" ] && break; sleep 0.1; done; focused; }
printf '#!/bin/sh\necho "$0 $*" | sed "s,.*/,," >"%s/started"\n' "$TEST_DIR" >"$TEST_DIR/manage"; chmod +x "$TEST_DIR/manage"
write_config <<C
{ "bar": { "left": [{ "bluetooth": { "manager": "$TEST_DIR/manage --here" } }] }, "hoverPeek": true }
C
export DBUS_SYSTEM_BUS_ADDRESS=$BUS_ADDRESS
python3 "$REPO/tests/vm/dbus_service.py" org.bluez "{\"/\": {}, \"$ADAPTER_PATH\": {\"$ADAPTER_INTERFACE\": {\"Powered\": true}}, \"$ADAPTER_PATH/1\": $(device_json Headset audio-headset true false), \"$ADAPTER_PATH/2\": $(device_json Mouse input-mouse true true 45), \"$ADAPTER_PATH/3\": $(device_json Stranger phone false false)}" "$TEST_DIR/changes" >>"$TEST_DIR/requests" & BLUEZ_PID=$!
sleep 1; record_focus; start_bar

echo "== the tab"
expect "what's connected, and its battery" "$(tab_text bluetooth)" "button: Bluetooth, Mouse: 45%"; move_cursor 600 600; screenshot Virtual-1 bluetooth
change_property "[\"$ADAPTER_PATH/2\", \"$BATTERY_INTERFACE\", {\"Percentage\": 12}]"; expect "the battery falls" "$(tab_text bluetooth)" "button: Bluetooth, Mouse: 12%"; screenshot Virtual-1 bluetooth-low
change_property "[\"$ADAPTER_PATH/2\", \"$BATTERY_INTERFACE\", null]"; expect "it tells no more" "$(tab_text bluetooth)" "button: Bluetooth, Mouse"
change_property "[\"$ADAPTER_PATH/2\", \"$BATTERY_INTERFACE\", {\"Percentage\": 80}]"; expect "a device that tells its battery again shows it again" "$(tab_text bluetooth)" "button: Bluetooth, Mouse: 80%"

echo "== the card"
click 25 17; sleep 0.8; screenshot Virtual-1 bluetooth-card
expect "only those that are paired are listed" "$(names_on_screen | grep -o 'Headset\|Mouse\|Stranger' | sort -u | paste -sd' ')" "Headset Mouse"; expect "the keyboard reaches the button for the headset" "$(move_focus_to "Connect: Headset" $TAB)" "button: Connect: Headset"
press_key $LEFT; expect "each read as one" "$(focused)" "label: Headset, not connected"; press_key $UP; expect "with its battery" "$(focused)" "label: Mouse, connected, 80%"
move_focus_to "button: Connect: Headset" $TAB >/dev/null
press_key $SPACE; sleep 0.3; screenshot Virtual-1 bluetooth-busy; press_key $SPACE; expect "pressing Connect twice asks BlueZ only once" "$(take_requests)" "connect $ADAPTER_PATH/1"
expect "connected: the keyboard's still on it" "$(wait_for_focus "button: Disconnect: Headset")" "button: Disconnect: Headset"
press_key $UP; expect "and where it was: after the mouse" "$(focused)" "button: Disconnect: Mouse"; move_focus_to "Disconnect: Headset" $TAB >/dev/null
press_key $SPACE; expect "Disconnect disconnects the device" "$(wait_for_focus "button: Connect: Headset") $(take_requests)" "button: Connect: Headset disconnect $ADAPTER_PATH/1"
change_property "[\"$ADAPTER_PATH/4\", \"$DEVICE_INTERFACE\", {\"Alias\": \"Pad\", \"Icon\": \"input-gaming\", \"Paired\": true, \"Connected\": false}]"
expect "a new one is announced" "$(take_announcements)" "new: Pad"; expect "one that's paired meanwhile" "$(move_focus_to ": Pad" $TAB)" "button: Connect: Pad"; press_key $UP; expect "a device paired while the card is open comes last in the list" "$(focused)" "button: Connect: Headset"; change_property "[\"$ADAPTER_PATH/4\", \"$DEVICE_INTERFACE\", null]"
expect "unpaired, and that isn't" "$(take_announcements)" ""; expect "the others stay put" "$(focused)" "button: Connect: Headset"; press_key $DOWN; expect "and it's there, with nothing to press" "$(focused)" "label: Pad, not connected"; screenshot Virtual-1 bluetooth-gone
move_focus_to "toggle button: Bluetooth" $TAB >/dev/null; press_key $SPACE; sleep 0.5; expect "the switch asks BlueZ to turn Bluetooth off" "$(take_requests)" "set $ADAPTER_PATH Powered 0"; sleep 0.5; screenshot Virtual-1 bluetooth-off
press_key $SPACE; sleep 0.5; expect "the switch asks BlueZ to turn Bluetooth on" "$(take_requests)" "set $ADAPTER_PATH Powered 1"
move_focus_to "Bluetooth settings" $TAB >/dev/null; press_key $SPACE; sleep 0.8; expect "the program for pairing" "$(cat "$TEST_DIR/started") $(card_state)" "manage --here "

echo "== gone and back"
kill $BLUEZ_PID; sleep 1; expect "the tab says off when BlueZ ends" "$(tab_text bluetooth)" "button: Bluetooth, off"; move_cursor 600 600
finish
