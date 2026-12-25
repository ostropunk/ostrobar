# bash tests/vm/services.sh: pills that run without being on the bar ("services"), and their choice in ⚙.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $UPOWER_PID $BUS_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
{ read -r BUS_ADDRESS; read -r BUS_PID; } < <(dbus-daemon --session --fork --print-address --print-pid)
UPOWER=org.freedesktop.UPower DEVICE_INTERFACE=org.freedesktop.UPower.Device UPOWER_PATH=/org/freedesktop/UPower; DISPLAY_DEVICE=$UPOWER_PATH/devices/DisplayDevice; : >"$TEST_DIR/changes"; : >"$TEST_DIR/notifications"
mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; export PATH=$TEST_DIR/bin:$PATH
write_config <<<'{ "bar": { "left": ["clock"], "right": ["settings"] }, "services": [{ "battery": { "warnAt": 30 } }, "lockKey"] }'
export DBUS_SYSTEM_BUS_ADDRESS=$BUS_ADDRESS
python3 "$REPO/tests/vm/dbus_service.py" $UPOWER "{\"$UPOWER_PATH\": {\"$UPOWER\": {\"OnBattery\": true}}, \"$DISPLAY_DEVICE\": {\"$DEVICE_INTERFACE\": {\"Type\": 2, \"IsPresent\": true, \"PowerSupply\": true, \"Percentage\": 62.0, \"State\": 2}}}" "$TEST_DIR/changes" & UPOWER_PID=$!
saved_services() { python3 - "$CONFIG" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); print(json.dumps(config.get("services")), json.dumps(config.get("extras")))
P
}
battery_status() { ostrobar battery get 2>&1; }
sleep 1; record_focus; start_bar

echo "== without being on the bar"
expect "the battery pill runs in the background and answers its command" "$(wait_until battery_status "62% · on battery")" "62% · on battery"; expect "with no tab" "$(is_on_bar battery)" 0
echo "[\"$DISPLAY_DEVICE\", \"$DEVICE_INTERFACE\", {\"Percentage\": 29.0}]" >>"$TEST_DIR/changes"; expect "with its own settings: low at 30" "$(wait_until "wc -l <$TEST_DIR/notifications" 1)" 1
expect "one that gives nothing is said to" "$(ostrobar config problems | grep -c 'lockKey.*can.t run in the background')" 1

echo "== in the settings"
ostrobar settings section pills; sleep 0.8; screenshot Virtual-1 services
expect "it says it's only that" "$(move_focus_to "Battery" $TAB)" "button: Battery, in the background, not on the bar"; press_key $SPACE; sleep 0.5; screenshot Virtual-1 services-battery
expect "Battery's page has the switch 'Keep working in the background'" "$(move_focus_to "Keep working in the background" $TAB)" "switch: Keep working in the background"; press_key $SPACE
expect "not any more: it stops" "$(wait_until "battery_status | grep -c '62\|29'" 0)" 0; expect "and is gone from the config" "$(saved_services)" '["lockKey"] null'; screenshot Virtual-1 services-gone
expect "it can be had again" "$(move_focus_to "Run Battery" $TAB)" "button: Run Battery in the background, without adding it to the bar"; press_key $SPACE
expect "the battery pill runs again when it's turned on in the settings" "$(wait_until battery_status "29% · on battery")" "29% · on battery"; expect "as the config says" "$(saved_services)" '["lockKey", "battery"] null'
press_key $ESC $ESC; ostrobar settings section pills; sleep 0.8; move_focus_to "Clock" $TAB >/dev/null; press_key $SPACE; sleep 0.5; move_focus_to "Keep working in the background" $TAB >/dev/null; press_key $SPACE; sleep 1
expect "one on the bar, with its extras" "$(saved_services)" '["lockKey", "battery", "clock"] {"clock.alarm": true}'; screenshot Virtual-1 services-clock; press_key $ESC $ESC

echo "== put on the bar, and taken away"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s/terminal"\n' "$TEST_DIR" >"$TEST_DIR/bin/kitty"; chmod +x "$TEST_DIR/bin/kitty"
stop_bar; write_config <<<'{ "bar": { "left": ["clock"], "right": ["settings"], "side": { "left": { "top": [] } } } }'; export TERMINAL=kitty; start_bar; record_focus; TAB_LIMIT=120
take_terminal_command() { attempts=0; until [ -s "$TEST_DIR/terminal" ] || [ $((attempts += 1)) -gt 25 ]; do sleep 0.2; done; tail -${1:-3} "$TEST_DIR/terminal" | paste -sd' '; rm -f "$TEST_DIR/terminal"; }
ostrobar settings section pills; sleep 1; tab_to "button: Add Battery"; press_key $SPACE; sleep 0.4; screenshot Virtual-1 services-where
tab_to "button: Add Battery: the left side bar"; press_key $SPACE; sleep 0.4; tab_to "button: Add Battery: middle"; screenshot Virtual-1 services-row; press_key $SPACE; expect "a terminal, for that row" "$(take_terminal_command)" "--add battery bar/side/left/middle"
ostrobar settings section pills; sleep 1; tab_to "button: Add Battery"; press_key $SPACE; sleep 0.4; tab_to "button: Cancel"; press_key $SPACE; sleep 0.4; tab_to "button: Add Battery"
ostrobar settings section pills; sleep 1; tab_to "button: Clock*"; press_key $SPACE; sleep 0.5; tab_to "button: Clock: Remove from the bar"; press_key $SPACE; expect "a terminal, to take it away" "$(take_terminal_command 2)" "--remove clock"
write_config <<<'{ "bar": { "left": ["clock"], "right": ["settings"] }, "services": ["lockKey", "battery", "clock"], "extras": { "clock.alarm": true } }'; sleep 1.5

echo "== off the bar"
python3 - "$CONFIG" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); config["bar"]["left"] = []; json.dump(config, open(sys.argv[1], "w"))
P
sleep 1.5; expect "the clock has no tab" "$(is_on_bar clock)" 0; expect "and still takes an alarm" "$(ostrobar clock alarm add "$(date -d '+1 hour' +%H:%M)" >/dev/null 2>&1 && echo yes)" yes
finish 'The pill "lockKey" can.t run in the background'
