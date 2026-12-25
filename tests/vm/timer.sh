# bash tests/vm/timer.sh: the clock and its timer: shown, used, ringing, and ringing without the bar. It sets the machine's
# clock an hour ahead for a moment, and back.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
. "$(dirname "$0")/ringing.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID $PLAYER_PIDS 2>/dev/null; stop_units; rm -rf "${TEST_DIR:?}"' EXIT
saved_timer() { cat "$TEST_DIR/state/ostrobar/pills/clock/timer.json"; }
# Saves a timer with N seconds left, as if the bar had been started again
save_running_timer() { mkdir -p "$TEST_DIR/state/ostrobar/pills/clock"; echo "{\"set\":300,\"state\":{\"running\":{\"ends\":$(($(date +%s%3N) + $1 * 1000))}}}" >"$TEST_DIR/state/ostrobar/pills/clock/timer.json"; }
use_stand_ins; start_players
configure_clock() { write_config <<<"{ \"language\": \"en\", \"bar\": { \"left\": [\"example\"], \"center\": [{ \"clock\": { $1 } }], \"right\": [{ \"clock\": { \"dateTime\": { \"clock\": \"12h\" } } }] } }"; }
configure_clock ''
[ $(date +%S) -gt 50 ] && sleep 11
start_bar; record_focus
clock_tab_value() { ostrobar bar pills | python3 -c "import json, sys; tab = [tab for tab in json.load(sys.stdin) if tab['pill'] == 'clock'][$1]; print(round(tab['$2']))"; }
CLOCK_X=$(($(clock_tab_value 0 x) + 20))

echo "== the time"
screenshot Virtual-1 closed; ostrobar bar navTo clock; sleep 0.5; expect "as the clock has it" "$(focused)" "button: Clock: $(date +%H:%M)"; press_key $ESC
TAB_WIDTH=$(clock_tab_value 0 width); expect "nothing kept, no unit" "$(active_units)" ""

echo "== used with the keyboard"
ostrobar bar navTo clock; sleep 0.4; press_key $SPACE; expect "it starts at Start" "$(focused)" "button: Start"; screenshot Virtual-1 ready
press_key $SPACE; sleep 1.2; expect "running, and the keyboard's where it was" "$(ostrobar clock timer state) $(focused)" "running button: Pause"; expect "a unit for the same end" "$(active_units)" "ostrobar-timer.timer waiting"; screenshot Virtual-1 running
expect "the running timer is saved" "$(saved_timer | grep -c running)" 1; press_key $SPACE; sleep 1; expect "paused: no unit" "$(ostrobar clock timer state) $(active_units)" "paused "; screenshot Virtual-1 paused
tab_to "button: 5 minutes more"; press_key $SPACE; tab_to "toggle button: 10 minutes"; press_key $SPACE; expect "a set time" "$(ostrobar clock timer state) $(saved_timer)" 'stopped {"set":600,"state":"ready"}'; screenshot Virtual-1 ten
tab_to "label: Timer 10:00"; press_key $ESC $ESC; move_cursor 600 600

echo "== with the mouse"
click $CLOCK_X 17; sleep 0.6; expect "a click opens it" "$(card_state)" '"open":"full"'; PANEL_X=$(($(clock_tab_value 0 x) + TAB_WIDTH / 2))
move_cursor $((PANEL_X - 30)) 139; ydotool mousemove -w -x 0 -y 1; sleep 0.4; timer_after_up=$(saved_timer); ydotool mousemove -w -x 0 -y -1; sleep 0.4; expect "the wheel over the minutes: up, down" "$timer_after_up $(saved_timer)" '{"set":660,"state":"ready"} {"set":600,"state":"ready"}'; screenshot Virtual-1 wheel
move_cursor $((PANEL_X + 30)) 139; ydotool mousemove -w -x 0 -y 1; sleep 0.4; expect "over the seconds" "$(saved_timer)" '{"set":601,"state":"ready"}'
click $CLOCK_X 17; sleep 0.5; expect "and closes it" "$(card_state)" ""; move_cursor 600 600

echo "== by commands"
expect "'clock timer start 10' answers running" "$(ostrobar clock timer start 10)" running; RUNNING_WIDTH=$(clock_tab_value 0 width); sleep 3; expect "as wide from second to second" "$(clock_tab_value 0 width)" "$RUNNING_WIDTH"
expect "paused and on" "$(ostrobar clock timer toggle) $(ostrobar clock timer toggle) $(ostrobar clock timer setRunning false) $(ostrobar clock timer setRunning true) $(ostrobar clock timer reset)" "paused running paused running stopped"
ostrobar clock timer start 100 >/dev/null; expect "too long: not 0" "$?" 1; ostrobar clock timer; sleep 0.5; expect "'clock timer' opens the timer's card" "$(card_state)" '"open":"full"'; ostrobar clock timer; sleep 0.5; expect "'clock timer' again closes the card" "$(card_state)" ""
ticks_before=$(awk '{print $14+$15}' /proc/$(pgrep -x ostrobar-clock)/stat); sleep 5; ticks_after=$(awk '{print $14+$15}' /proc/$(pgrep -x ostrobar-clock)/stat); expect "at rest it does nothing" "$((ticks_after - ticks_before))" 0

echo "== ringing"
stop_bar; save_running_timer 6; start_bar; expect "a restart keeps it" "$(ostrobar clock timer state)" running; sleep 5.5; expect "it rings: its panel opens" "$(card_state)" '"open":"full"'; screenshot Virtual-1 rings
expect "one notification says that the timer is done" "$(take_lines "$TEST_DIR/notes")" "The timer is done The 05:00 timer is done"; expect "what played is silent, the rest left alone" "$(take_lines "$TEST_DIR/music")" "one Pause"; expect "a timer that's done plays its sound" "$(head -1 "$TEST_DIR/played")" on
expect "the keyboard's on Stop" "$(focused)" "button: Stop"; press_key $SPACE; sleep 0.5; expect "stopped, and closed" "$(ostrobar clock timer state) $(card_state)" "stopped "; expect "what played goes on" "$(take_lines "$TEST_DIR/music")" "one Play"; expect "the sound's cut" "$(tail -1 "$TEST_DIR/played") $(pgrep -fc "$TEST_DIR/bin/pw-play")" "off 0"
expect "its unit hasn't rung it too" "$(active_units)" ""
restart_ringing() { stop_bar; save_running_timer 4; start_bar; sleep 3; expect "the timer rings and opens its card" "$(card_state)" '"open":"full"'; take_lines "$TEST_DIR/notes" >/dev/null; take_lines "$TEST_DIR/music" >/dev/null; }
restart_ringing; answer_notification again; expect "restarted in its notification" "$(ostrobar clock timer state) $(sound_state) $(take_lines "$TEST_DIR/music")" "running 0 one Play"; ostrobar clock timer reset >/dev/null
restart_ringing; answer_notification stop; expect "Stop in the notification stops the timer, its sound and its card" "$(ostrobar clock timer state) $(card_state) $(sound_state)" "stopped  0"
restart_ringing; tab_to "button: Restart"; press_key $SPACE; sleep 0.5; expect "↻: on with the same time" "$(ostrobar clock timer state) $(saved_timer | grep -o '"set":300') $(card_state)" 'running "set":300 '; ostrobar clock timer reset >/dev/null
restart_ringing; press_key $ESC; sleep 0.4; expect "Esc closes, and it rings on" "$(card_state) $(sound_state)" " on"; screenshot Virtual-1 rings-closed; click $CLOCK_X 17; sleep 0.8; expect "a click on the time silences it" "$(card_state) $(pgrep -fc "$TEST_DIR/bin/pw-play") $(take_lines "$TEST_DIR/music")" " 0 one Play"; move_cursor 600 600
restart_ringing; click $CLOCK_X 17; sleep 0.8; expect "so does one while it's open" "$(card_state) $(pgrep -fc "$TEST_DIR/bin/pw-play")" " 0"; move_cursor 600 600
stop_bar; save_running_timer 5; start_bar; move_cursor $CLOCK_X 17; sleep 0.5; move_cursor 600 600; sleep 4; expect "hovered before it rings: it rings all the same" "$(card_state) $(sound_state)" '"open":"full" on'; press_key $SPACE
stop_bar; save_running_timer 6; start_bar; click $CLOCK_X 17; move_cursor 600 600; sleep 5; expect "and with its panel open" "$(card_state) $(sound_state)" '"open":"full" on'; ostrobar clock timer reset >/dev/null; sleep 0.4; expect "a command silences it too" "$(pgrep -fc "$TEST_DIR/bin/pw-play")" 0; press_key $ESC
move_cursor $CLOCK_X 17; sleep 0.4; move_cursor 600 600; sleep 0.4; ostrobar clock timer; sleep 0.5; expect "hovered, a command still opens it" "$(card_state)" '"open":"full"'; press_key $ESC
configure_clock '"ringFor": 4'; restart_ringing; sleep 4; expect "nobody there: after a while it's silent, and so is the music" "$(card_state) $(pgrep -fc "$TEST_DIR/bin/pw-play") $(take_lines "$TEST_DIR/music")" " 0 "

echo "== the clock is set"
ostrobar clock timer start 30 >/dev/null; sleep 1; sudo date -s '+1 hour' >/dev/null; sleep 1.2; expect "it rings at once" "$(card_state)" '"open":"full"'; ostrobar bar nav >/dev/null; sudo date -s '-1 hour' >/dev/null; sleep 0.5; press_key $ESC; click $CLOCK_X 17; move_cursor 600 600; sleep 0.6
ostrobar bar navTo clock; sleep 0.5; expect "and back it shows the time" "$(focused | cut -d: -f2-)" " Clock: $(date +%H:%M)"; press_key $ESC

echo "== without the bar"
export PATH=$ORIGINAL_PATH; stop_bar; stop_units; save_running_timer 8; start_bar; sleep 1; stop_bar; expect "the bar's gone, its unit is there" "$(active_units)" "ostrobar-timer.timer waiting"
attempts=0; until pgrep -f "pw-play /usr" >/dev/null || [ $((attempts += 1)) -gt 55 ]; do sleep 0.2; done; expect "the timer rings without the bar" "$(active_units) $(pgrep -f 'pw-play /usr' | wc -l | sed 's/[1-9]/on/')" "ostrobar-timer.service running on"
start_bar; sleep 1; expect "the bar's back: it's at rest" "$(ostrobar clock timer state)" stopped; stop_units; sleep 0.5; expect "no sound is left when the units are stopped" "$(pgrep -f 'pw-play /usr' | wc -l)" 0
expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0
grep -E "WARN|warn|CRITICAL|panick|error|clock" "$BAR_LOG" | cut -c1-160 | sort | uniq -c | head -8
echo "$FAILED_COUNT failed"
