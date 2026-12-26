# bash tests/vm/automations.sh: what happens by itself: the theme, a mode, do not disturb, what's sent to pills, programs and the night
# light, by the time, the weather and the windows. The weather's a test pill's, hyprsunset a stand-in.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
at_end 'pkill -x kitty'
mkdir -p "$TEST_DIR/bin" "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/taker" "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/messages WEATHER='{"condition": "snow", "temperature": -2, "hours": []}'; : >"$MESSAGE_LOG"; : >"$TEST_DIR/hyprsunset-commands"
printf '#!/bin/sh\n[ "$1" = hyprsunset ] || exec /usr/bin/hyprctl "$@"\nshift; echo "$*" >>"%s/hyprsunset-commands"; echo ok\n' "$TEST_DIR" >"$TEST_DIR/bin/hyprctl"; chmod +x "$TEST_DIR/bin/hyprctl"; export PATH=$TEST_DIR/bin:$PATH
open_window() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty --class $1\", { workspace = \"$2\" })" >/dev/null; }
active_automations() { ostrobar automations now; }
# configure_automations AUTOMATIONS [MORE]: writes a config
configure_automations() { write_config <<<"{ \"theme\": \"everforest/dark\", \"bar\": { \"left\": [\"taker\"], \"right\": [\"notification\"] }, \"modes\": { \"work\": { \"aboveFullscreen\": true }, \"rest\": { \"aboveFullscreen\": true } },
  \"extras\": { \"taker.good\": true, \"notification.doNotDisturb\": true }, \"automations\": [$1] ${2:-} }"; }
automation_unit_count() { systemctl --user list-units --plain --no-legend 'ostrobar-automation-*' | wc -l; }
HOUR_AGO=$(date -d '-1 hour' +%H:%M) HOUR_AHEAD=$(date -d '+1 hour' +%H:%M)
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "1" })' >/dev/null

echo "== by the time"
configure_automations "{ \"from\": \"$HOUR_AHEAD\", \"to\": \"$HOUR_AGO\", \"variant\": \"dark\", \"doNotDisturb\": false }, { \"from\": \"$HOUR_AGO\", \"to\": \"$HOUR_AHEAD\", \"variant\": \"light\", \"doNotDisturb\": true, \"mode\": \"work\", \"set\": { \"text/plain\": 30 } }"
start_bar
expect "the automation for this hour gives the light theme" "$(wait_until 'ostrobar theme get' everforest/light)" everforest/light; expect "do not disturb" "$(wait_until 'ostrobar notification doNotDisturbState' on)" on; expect "the automation for this hour turns its mode on" "$(wait_until 'ostrobar mode get' work)" work
expect "a setting, to the pill that takes it" "$(grep -c '^taker.good from automations: text/plain 30' "$MESSAGE_LOG")" 1; screenshot Virtual-1 automations
expect "the list of active automations has each of them, with when it ends" "$(active_automations)" "light until $HOUR_AHEAD (automation 2) · mode work until $HOUR_AHEAD (automation 2) · do-not-disturb on until $HOUR_AHEAD (automation 2) · text/plain 30 until $HOUR_AHEAD (automation 2)"
ostrobar theme dark >/dev/null; ostrobar notification setDoNotDisturb false >/dev/null; ostrobar mode set off >/dev/null; active_automations >/dev/null; sleep 1
expect "what's changed by hand holds" "$(ostrobar theme get) $(ostrobar notification doNotDisturbState) $(ostrobar mode get)" "everforest/dark off none (by hand)"
sleep 1; expect "also the mode, whatever the windows do" "$(open_window other 1; sleep 1.5; pkill -x kitty; sleep 0.5; ostrobar mode get | cut -d' ' -f1)" none
stop_bar; start_bar; sleep 1.5; expect "after a restart too" "$(ostrobar theme get) $(ostrobar notification doNotDisturbState)" "everforest/dark off"; expect "and nothing's sent twice" "$(grep -c '^taker.good from auto' "$MESSAGE_LOG")" 1
ostrobar notification setDoNotDisturb true >/dev/null; configure_automations ""; expect "over: taken back" "$(wait_until "grep -c '^withdrawn automations:' $MESSAGE_LOG" 1) $(wait_until 'ostrobar notification doNotDisturbState' off) $(ostrobar mode get)" "1 off none"; expect "without automations, the list of active ones says that there are none" "$(active_automations)" "no automations"

echo "== an automation is changed while it holds"
changed_automation() { configure_automations "{ \"from\": \"$HOUR_AGO\", \"to\": \"$HOUR_AHEAD\", \"mode\": \"$1\", \"set\": { \"text/plain\": $2 } }"; }
changed_automation work 40; expect "its mode is on" "$(wait_until 'ostrobar mode get' work)" work; changed_automation rest 50; expect "it gets another mode" "$(wait_until 'ostrobar mode get' rest)" rest
expect "and the pill gets the new value" "$(wait_until "grep -c '^taker.good from automations: text/plain 50' $MESSAGE_LOG" 1)" 1; configure_automations ""; wait_until 'ostrobar mode get' none >/dev/null

echo "== by the weather and the windows"
configure_automations "{ \"weather\": \"rain\", \"variant\": \"dark\" }, { \"weather\": [\"snow\"], \"temperature\": { \"below\": 0 }, \"variant\": \"light\" }"
expect "the weather, as a pill says" "$(wait_until 'ostrobar theme get' everforest/light)" everforest/light; expect "it's said too" "$(active_automations | grep -o '(snow.*')" "(snow, -2 °C)"
configure_automations "{ \"app\": \"^steam\$\", \"launch\": \"sleep 600\", \"close\": true }"; sleep 1.5; expect "no such window: nothing" "$(automation_unit_count)" 0
open_window steam "3 silent"; expect "a window: a program starts" "$(wait_until automation_unit_count 1)" 1; active_automations >/dev/null; sleep 0.5; stop_bar; start_bar; sleep 1.5; expect "once, over a restart" "$(automation_unit_count)" 1
pkill -x kitty; expect "the window goes: it's stopped" "$(wait_until automation_unit_count 0)" 0

echo "== the night light"
configure_automations '{ "nightLight": 3500 }' ', "nightLightExceptions": { "apps": ["^krita"], "fullscreen": true }'
expect "the night light sets the screen to 3500 K" "$(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" 'temperature 3500')" "temperature 3500"; open_window krita 1; expect "not where colours matter" "$(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" identity)" identity; expect "the list says that the night light is paused because of krita" "$(active_automations | grep -o 'paused.*)')" "paused (krita) until $(date -d tomorrow +00:00) (automation 1)"
pkill -x kitty; expect "the night light comes back when krita closes" "$(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" 'temperature 3500')" "temperature 3500"
expect "paused by hand" "$(ostrobar nightLight toggle) $(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" identity)" "night light paused identity"; expect "'nightLight setPause false' brings the night light back" "$(ostrobar nightLight setPause false) $(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" 'temperature 3500')" "night light on temperature 3500"
configure_automations '{ "nightLight": 3500 }' ', "automationsOn": false'; expect "with automationsOn false the night light goes, and the list says off" "$(wait_until "tail -1 $TEST_DIR/hyprsunset-commands" identity) $(active_automations)" "identity off"; expect "no night light to pause" "$(ostrobar nightLight toggle)" "no night light now"

echo "== the switch in ⚙"
configure_automations "{ \"from\": \"$HOUR_AGO\", \"to\": \"$HOUR_AHEAD\", \"variant\": \"light\", \"doNotDisturb\": true }"; python3 - "$CONFIG" <<'C'
import sys; path = sys.argv[1]; text = open(path).read(); open(path, "w").write(text.replace('"right": [', '"right": ["settings", ', 1))
C
sleep 1.5; record_focus; ostrobar settings section theme; sleep 0.8; attempts=0; until focused | grep -q 'Follow the automations' || [ $((attempts += 1)) -gt 70 ]; do press_key $TAB; done; expect "past the themes, with Tab" "$(focused | grep -o 'Follow the automations')" "Follow the automations"; screenshot Virtual-1 switch
press_key $SPACE; expect "off: it's written" "$(wait_until "grep -c '\"automationsOn\": false' $CONFIG" 1) $(active_automations)" "1 off"; sleep 0.8; screenshot Virtual-1 switch-off; expect "still on it" "$(focused | grep -c 'Follow the automations')" 1
press_key $SPACE; expect "on again: nothing left of one's own" "$(wait_until "grep -c automationsOn $CONFIG" 0)" 0; sleep 0.8; screenshot Virtual-1 switch-on; expect "and they're followed" "$(active_automations | grep -c 'light until')" 1; press_key $ESC $ESC; kill $FOCUS_RECORDER_PID 2>/dev/null

echo "== mistakes"
configure_automations '{ "from": "noon", "to": "13:00", "doNotDisturb": true }, { "from": "10:00" }, { "from": "sunset", "to": "sunrise", "doNotDisturb": true }, { "mode": "nope" }'; sleep 1.5; active_automations >/dev/null
expect "each is said" "$(grep -c 'config: automation' "$BAR_LOG")" 4
finish 'config: automation [124]: '
