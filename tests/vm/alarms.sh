# bash tests/vm/alarms.sh: the clock's alarms: made, changed, ringing, snoozed, missed, sent by other pills, and ringing without
# the bar.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; . "$(dirname "$0")/ringing.sh"
at_end 'kill $PLAYER_PIDS 2>/dev/null; stop_units'
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"
CLOCK_STATE_DIR=$TEST_DIR/state/ostrobar/pills/clock
# Prints each alarm: its time, whether it is daily, whether it is on, and its label
saved_alarms() { python3 -c "import json; print(' '.join('%02d:%02d%s%s%s%s' % (*divmod(alarm['minutes'], 60), '*' if alarm['daily'] else '', '' if alarm['on'] else '-', 'z' if alarm['snoozed'] else '', alarm['label'] and '=' + alarm['label']) for alarm in json.load(open('$CLOCK_STATE_DIR/alarms.json'))))"; }
# save_alarms SECONDS DAILY LABEL…: saves alarms that ring in so many seconds, as if the bar had been started again
save_alarms() { mkdir -p "$CLOCK_STATE_DIR"; python3 - "$@" >"$CLOCK_STATE_DIR/alarms.json" <<'P'
import json, sys, time
now, args = time.time(), sys.argv[1:]
alarm_entry = lambda i, seconds, daily, label: {"id": str(i + 1), "minutes": (ring_time := time.localtime(now + int(seconds))).tm_hour * 60 + ring_time.tm_min, "daily": daily == "daily", "on": True, "at": int((now + int(seconds)) * 1000), "snoozed": None, "label": label}
print(json.dumps([alarm_entry(i, *args[i * 3:i * 3 + 3]) for i in range(len(args) // 3)]))
P
}
extras_setting='"extras": { "clock.alarm": true, "taker.note": true }'
configure_clock() { write_config <<<"{ \"language\": \"en\", ${2:+$2,} \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"], \"center\": [{ \"clock\": { ${1} } }] }, $extras_setting }"; }
use_stand_ins; start_players; configure_clock
start_bar; record_focus
CLOCK_X=$(tab_value clock 'round(tab["x"]) + 20')

echo "== made with the keyboard"
ostrobar bar focusPill clock; sleep 0.4; press_key $SPACE; tab_to "toggle button: Alarm"; press_key $SPACE; screenshot Virtual-1 none
tab_to "toggle button: 07:30"; press_key $SPACE; tab_to "text: Alarm"; ydotool key 29:1 30:1 30:0 29:0; wtype "0643"; tab_to "toggle button: every day"; press_key $SPACE
tab_to "button: Add the alarm"; press_key $SPACE; expect "a typed time, every day" "$(saved_alarms)" "06:43*"; expect "an alarm that's on has a waiting systemd timer" "$(active_units)" "ostrobar-alarm-$(python3 -c "import json; print(json.load(open('$CLOCK_STATE_DIR/alarms.json'))[0]['id'])").timer waiting"; screenshot Virtual-1 one
tab_to "switch: 06:43*"; press_key $SPACE; sleep 0.6; expect "off: no unit" "$(saved_alarms) $(active_units)" "06:43*- "; screenshot Virtual-1 off; press_key $SPACE
tab_to "toggle button: 06:43, every day"; press_key $SPACE; expect "pressing 'every day' again makes the alarm ring only once" "$(saved_alarms)" "06:43"; tab_to "button: 06:43, Delete"; press_key $SPACE; expect "Delete removes the alarm" "$(saved_alarms)" ""; press_key $ESC $ESC; move_cursor 600 600

echo "== by commands"
expect "'clock alarm add' takes 23:59 and 7:30 pm, and both alarms are saved" "$(ostrobar clock alarm add 23:59) $(ostrobar clock alarm add 7:30 pm) $(saved_alarms)" "Alarm 23:59 Alarm 19:30 19:30 23:59"; ostrobar clock alarm add 25:00 >/dev/null; expect "no time: not 0" "$?" 1
ostrobar clock alarm remove 19:30; expect "'clock alarm remove 19:30' removes only that alarm" "$(saved_alarms)" "23:59"; expect "none to stop" "$(ostrobar clock alarm stop)" "ostrobar: nothing rings"
for alarm_time in 1:00 2:00 3:00 4:00 5:00; do ostrobar clock alarm add $alarm_time >/dev/null; done; ostrobar clock alarm; sleep 0.6; expect "'clock alarm' opens the card" "$(card_state)" '"open":"full"'; screenshot Virtual-1 many; ostrobar clock timer; sleep 0.4; expect "the other page, still open" "$(card_state)" '"open":"full"'; ostrobar clock timer; sleep 0.5; expect "'clock timer' while the timer's page is open closes the card" "$(card_state)" ""

echo "== ringing"
# restart_with_alarms SECONDS…: the first alarm rings that soon. It waits until an alarm at 4 s rings, but not for a later one
restart_with_alarms() { stop_bar; stop_units; save_alarms "$@"; start_bar; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/music"; : >"$MESSAGE_LOG"; if [ "$1" = 4 ]; then wait_until card_state '"open":"full"' >/dev/null; sleep 0.4; else sleep 2; fi; }
restart_with_alarms 4 once Dentist 400 daily ""; current_time=$(date +%H:%M); expect "an alarm that's due opens the card and plays its sound" "$(card_state) $(sound_state)" '"open":"full" on'; screenshot Virtual-1 rings; expect "a ringing alarm shows a notification with its time and label" "$(take_lines "$TEST_DIR/notifications" | sed 's/[0-9:]\{5\}/T/')" "Alarm T Dentist"; expect "the pill that shows notifications elsewhere is sent the alarm" "$(grep -c 'taker.note from clock: notification ⏰ Alarm .* · Dentist' "$MESSAGE_LOG")" 1
expect "the keyboard is on Stop when an alarm rings" "$(focused)" "button: Stop"; press_key $SPACE; sleep 0.5; expect "stopped: it stays, off" "$(card_state) $(sound_state) $(saved_alarms | grep -o '[^ ]*Dentist' | cut -c6-) $(take_lines "$TEST_DIR/music")" " 0 -=Dentist one Pause;one Play"
restart_with_alarms 4 daily ""; tab_to "button: Snooze 5 min"; press_key $SPACE; sleep 0.8; expect "Snooze closes the card, stops the sound and starts a new systemd timer" "$(card_state) $(sound_state) $(saved_alarms | cut -c6-) $(active_units)" ' 0 *z ostrobar-alarm-1.timer waiting'; move_cursor 600 600; screenshot Virtual-1 snoozed
configure_clock '"snoozeMinutes": 9'; restart_with_alarms 4 daily ""; tab_to "button: Snooze 9 min"; press_key $SPACE; sleep 0.8; expect "as long as you say" "$(focused | grep -c 'Snooze 9')" 1; configure_clock
restart_with_alarms 4 once ""; answer_notification again; expect "snoozed in its notification" "$(card_state) $(sound_state) $(saved_alarms | cut -c6-)" " 0 -z"
restart_with_alarms 4 once ""; answer_notification stop; expect "Stop in the notification closes the card, stops the sound and turns the alarm off" "$(card_state) $(sound_state) $(saved_alarms | cut -c6-)" " 0 -"
restart_with_alarms 4 once ""; ostrobar clock alarm snooze; sleep 0.4; expect "by a command" "$(sound_state) $(saved_alarms | cut -c6-)" "0 -z"
restart_with_alarms 4 once one 5 daily two; sleep 1; expect "two at once" "$(take_lines "$TEST_DIR/notifications" | sed 's/[0-9:]\{5\}/T/g')" "Alarm T one;Alarm T two"; ostrobar clock alarm stop; sleep 0.4; expect "one answer for both" "$(sound_state) $(saved_alarms | sed 's/[0-9:]\{5\}//g') $(take_lines "$TEST_DIR/music")" "0 -=one *=two one Pause;one Play"
restart_with_alarms 8 once ""; ostrobar clock alarm; sleep 0.6; expect "its page is open" "$(focused)" "button: Add the alarm"; sleep 3.5; expect "it rings there: the keyboard's on Stop" "$(sound_state) $(focused)" "on button: Stop"; press_key $SPACE; expect "Stop silences the alarm that rang while the card was open" "$(sound_state)" 0
restart_with_alarms 8 once ""; ostrobar clock alarm; sleep 0.6; for i in 1 2; do ydotool key 42:1 $TAB:1 $TAB:0 42:0; sleep 0.3; done; expect "in the field" "$(focused)" "text: Alarm"; ydotool key 29:1 30:1 30:0 29:0; wtype "0512"; sleep 4.5; expect "typing doesn't silence it" "$(sound_state) $(card_state)" 'on "open":"full"'; ostrobar clock alarm stop
restart_with_alarms 4 once ""; expect "an alarm that's due plays its sound, before a timer is started" "$(sound_state)" on; ostrobar clock timer start 10 >/dev/null; sleep 0.4; expect "a timer set meanwhile silences it, and runs" "$(sound_state) $(ostrobar clock timer state)" "0 running"; ostrobar clock timer reset >/dev/null

echo "== missed"
stop_bar; stop_units; save_alarms -3600 once Lunch -7200 daily "" 4000 once ""; : >"$TEST_DIR/notifications"; start_bar; expect "told of, once" "$(take_lines "$TEST_DIR/notifications" | sed 's/[0-9:]\{5\}/T/g') $(sound_state)" "You missed an alarm T · Lunch, T (the computer was off) 0"; expect "the daily one goes on" "$(saved_alarms | sed 's/[0-9:]\{5\}//g' | tr ' ' '\n' | sort | paste -sd' ')" " * -=Lunch"
stop_bar; start_bar; expect "after a restart the missed alarm isn't told of again" "$(take_lines "$TEST_DIR/notifications")" ""

echo "== for other pills"
stop_bar; stop_units; rm "$CLOCK_STATE_DIR/alarms.json"; start_bar
event_ics() { printf 'BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:%s\r\nDTSTART:%s\r\nSUMMARY:%s\r\nBEGIN:VALARM\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR' "$1" "$2" "$3"; }
event_day=$(date -d '+3 days' +%Y%m%d)
expect "who takes an event" "$(ostrobar giver targets text/calendar)" clock.alarm
receipt=$(ostrobar giver send clock.alarm text/calendar "$(event_ics a ${event_day}T101000 Dentist)"); expect "an alarm at its reminder" "${receipt#* } $(saved_alarms)" "Alarm 10:00 10:00=Dentist"
receipt=$(ostrobar giver send clock.alarm text/calendar "$(event_ics a ${event_day}T111500 Dentist)"); expect "moved, not doubled" "${receipt#* } $(saved_alarms)" "Alarm 11:05 11:05=Dentist"
expect "the pill that sent the event is told that its alarm is active" "$(ostrobar giver state clock.alarm "${receipt%% *}")" active; : >"$TEST_DIR/focus"; ostrobar clock alarm; sleep 0.8; expect "opened the first time, on its page: the keyboard's on +" "$(focused)" "button: Add the alarm"; screenshot Virtual-1 event; ostrobar clock alarm; sleep 0.4
expect "a day that's been" "$(ostrobar giver send clock.alarm text/calendar "$(event_ics a 20200101T101000 Old)")" "None Old: the time has already passed"; expect "a notification says why no alarm was set for an event that has passed" "$(take_lines "$TEST_DIR/notifications")" "No alarm is set Old: the time has already passed"
expect "a whole day" "$(ostrobar giver send clock.alarm text/calendar "$(event_ics a $event_day Party)")" "None Party lasts all day, so there is no time to ring at"; expect "a reminder ages before" "$(ostrobar giver send clock.alarm text/calendar "$(event_ics a ${event_day}T101000 Far | sed "s/PT10M/PT999999999999999S/")")" "None Far: the time has already passed"; expect "text that isn't an event is refused, with the reason" "$(ostrobar giver send clock.alarm text/calendar hello)" "None Only events can have an alarm"
ostrobar giver withdraw clock.alarm "${receipt%% *}" >/dev/null; sleep 0.4; expect "an event that its sender withdraws loses its alarm" "$(saved_alarms)" ""; expect "the sender is told that the withdrawn event's alarm is gone" "$(ostrobar giver state clock.alarm "${receipt%% *}")" gone

echo "== its own clock"
configure_clock '"dateTime": { "clock": "12h", "date": "ddd d MMM" }, "ringElsewhere": false'; sleep 1.6; ostrobar clock alarm add 19:30 >/dev/null; ostrobar clock alarm; sleep 0.6; screenshot Virtual-1 twelve; ostrobar clock alarm; expect "'clock alarm add' answers with the 12-hour clock when that's chosen" "$(ostrobar clock alarm add 19:30)" "Alarm 7:30 PM"
restart_with_alarms 4 once ""; expect "not elsewhere, when that's off" "$(sound_state) $(grep -c notification "$MESSAGE_LOG")" "on 0"; ostrobar clock alarm stop

echo "== without the bar"
export PATH=$ORIGINAL_PATH; stop_bar; stop_units; save_alarms 8 once Dentist; start_bar; sleep 1; expect "the alarm has a waiting systemd timer before the bar stops" "$(active_units)" "ostrobar-alarm-1.timer waiting"; stop_bar; attempts=0; until pgrep -f "pw-play /usr" >/dev/null || [ $((attempts += 1)) -gt 55 ]; do sleep 0.2; done; expect "the alarm rings without the bar" "$(active_units) $(pgrep -f 'pw-play /usr' | wc -l | sed 's/[1-9]/on/')" "ostrobar-alarm-1.service running on"
use_stand_ins; : >"$TEST_DIR/notifications"; start_bar; expect "the bar's back: not missed, and off" "$(take_lines "$TEST_DIR/notifications") $(saved_alarms | cut -c6-) $(sound_state)" " -=Dentist 0"; stop_units; sleep 0.5; expect "no alarm unit or sound is left at the end" "$(active_units) $(pgrep -f 'pw-play /usr' | wc -l)" " 0"
# notify-send is a stand-in here, so there is no server to remove its notifications.
finish 'clock: the notification can.t be removed: '
