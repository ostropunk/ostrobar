# bash tests/vm/battery.sh: a laptop's battery and the power profiles, with a bus and services of its own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $UPOWER_PID $PROFILES_PID $BUS_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
{ read -r BUS_ADDRESS; read -r BUS_PID; } < <(dbus-daemon --session --fork --print-address --print-pid)
UPOWER=org.freedesktop.UPower DEVICE_INTERFACE=org.freedesktop.UPower.Device UPOWER_PATH=/org/freedesktop/UPower PROFILES=org.freedesktop.UPower.PowerProfiles; DISPLAY_DEVICE=$UPOWER_PATH/devices/DisplayDevice
: >"$TEST_DIR/changes"; : >"$TEST_DIR/no-changes"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/notifications"
change_property() { echo "$1" >>"$TEST_DIR/changes"; sleep 0.8; }
mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; export PATH=$TEST_DIR/bin:$PATH
write_config <<<'{ "bar": { "left": ["battery", "clock"] }, "hoverPeek": true }'
export DBUS_SYSTEM_BUS_ADDRESS=$BUS_ADDRESS
battery_properties='"Type": 2, "IsPresent": true, "PowerSupply": true, "Percentage": 62.0, "State": 2, "TimeToEmpty": 8100, "TimeToFull": 0, "EnergyRate": 8.24'
python3 "$REPO/tests/vm/dbus_service.py" $UPOWER "{\"$UPOWER_PATH\": {\"$UPOWER\": {\"OnBattery\": true}}, \"$DISPLAY_DEVICE\": {\"$DEVICE_INTERFACE\": {$battery_properties}}, \"$UPOWER_PATH/devices/mouse\": {\"$DEVICE_INTERFACE\": {\"Type\": 5, \"IsPresent\": true, \"PowerSupply\": false, \"Capacity\": 50.0}}, \"$UPOWER_PATH/devices/battery_BAT0\": {\"$DEVICE_INTERFACE\": {$battery_properties, \"Capacity\": 91.4}}}" "$TEST_DIR/changes" & UPOWER_PID=$!
python3 "$REPO/tests/vm/dbus_service.py" $PROFILES "{\"$UPOWER_PATH/PowerProfiles\": {\"$PROFILES\": {\"ActiveProfile\": \"balanced\", \"Profiles\": [\"power-saver\", \"balanced\"]}}}" "$TEST_DIR/no-changes" >"$TEST_DIR/requests" & PROFILES_PID=$!
sleep 1; record_focus; start_bar

echo "== the tab"
expect "the tab says the level and that it's on battery" "$(tab_text battery)" "button: Battery, 62%, on battery"; expect "'battery get' prints the level and the time left" "$(ostrobar battery get)" "62% · on battery · 2 hours 15 minutes left"

echo "== the card"
move_cursor 600 600; click 25 17; sleep 0.8; screenshot Virtual-1 battery
expect "what it draws, and its health" "$(move_focus_to health $UP)" "label: 8.2 watts · battery health 91%"
expect "the profiles there are" "$(move_focus_to "Power saver" >/dev/null; move_focus_to Balanced $RIGHT)" "toggle button: Balanced"; expect_none "the profile Performance, which the computer lacks, isn't offered" Performance "$REPO/pills/battery/languages/en.json" <(names_on_screen)
move_focus_to "Power saver" $TAB >/dev/null; press_key $SPACE; sleep 0.5; expect "one is chosen" "$(cat "$TEST_DIR/requests")" "set $UPOWER_PATH/PowerProfiles ActiveProfile power-saver"; screenshot Virtual-1 battery-saver; press_key $ESC; move_cursor 600 600

echo "== low, and charging"
expect "nothing's said yet" "$(cat "$TEST_DIR/notifications")" ""
change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"Percentage\": 10.0}]"; change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"Percentage\": 9.0}]"; screenshot Virtual-1 battery-low
expect "it's said, once" "$(cat "$TEST_DIR/notifications")" "-a ostrobar -i battery-caution -u critical -- The battery is low 10% left. Plug in the charger."
change_property "[\"$UPOWER_PATH\", \"$UPOWER\", {\"OnBattery\": false}]"; change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"State\": 1, \"TimeToFull\": 3600}]"
expect "the tab says that the battery is charging" "$(tab_text battery)" "button: Battery, 9%, charging"; expect "until it's full" "$(ostrobar battery get)" "9% · charging · full in 1 hour"; screenshot Virtual-1 battery-charging
change_property "[\"$UPOWER_PATH\", \"$UPOWER\", {\"OnBattery\": true}]"; change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"State\": 2}]"; expect "and low again" "$(wc -l <"$TEST_DIR/notifications")" 2

echo "== none"
change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"IsPresent\": false}]"; expect "it isn't there" "$(ostrobar battery get) $(is_on_bar battery)" "no battery 0"
change_property "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"IsPresent\": true}]"; expect "a battery that's put back is on the bar again" "$(is_on_bar battery)" 1
finish
