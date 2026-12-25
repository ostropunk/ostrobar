# bash tests/vm/dates.sh: ⚙'s page for dates and times: what it writes, and the clock saying it that way at once.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; systemctl --user stop "ostrobar-alarm-*" 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
# What the keyboard is on, with its present name. It moves away and back, so that the name is said again
focused_again() { press_key $TAB; ydotool key 42:1 $TAB:1 $TAB:0 42:0; sleep 0.4; focused; }
# Prints "dateTime" in the config
date_settings() { grep -o '"dateTime": {[^}]*}' "$CONFIG"; }
TAB=15 SPACE=57 ENTER=28 UP=103 DOWN=108 HOME_KEY=102 ESC=1
cat >"$CONFIG" <<'C'
// mine
{
    "language": "sv",
    "bar": { "left": ["clock"], "right": ["settings"] }
}
C
start_bar; record_focus

echo "== as the language has it"
ostrobar settings section dateTime; sleep 0.8; screenshot Virtual-1 dates-sv; expect "nothing's written by looking" "$(date_settings)" ""
tab_to "toggle button: Klocka: *"; expect "24 hours, with a star" "$(focused | sed 's/[0-9][0-9]:[0-9][0-9]/T/')" "toggle button: Klocka: 24-timmars (T) *"

echo "== chosen"
# Wait for the next minute. The lists are then made again while the keyboard is in them.
sleep $((61 - 10#$(date +%S)))
press_key $SPACE $DOWN $ENTER; sleep 1; expect "choosing the 12-hour clock is written in the config" "$(date_settings)" '"dateTime": { "clock": "12h" }'; expect "the keyboard's still on it" "$(focused_again | sed 's/(.*)/(T)/')" "toggle button: Klocka: 12-timmars (T)"
tab_to "toggle button: Datum: *"; expect "ISO when nothing's said" "$(focused)" "toggle button: Datum: $(date +%F)"; press_key $SPACE $DOWN $ENTER; sleep 1; expect "choosing the day first is written in the config" "$(date_settings)" '"dateTime": { "clock": "12h", "date": "dmy" }'; expect "shown as it looks" "$(focused_again)" "toggle button: Datum: $(date +%d/%m/%Y)"
screenshot Virtual-1 dates-chosen

echo "== a pattern of one's own"
press_key $SPACE $DOWN $DOWN $DOWN $DOWN $ENTER; sleep 0.8; expect "nothing's written yet" "$(date_settings)" '"dateTime": { "clock": "12h", "date": "dmy" }'
tab_to "text: Ditt eget"; wtype "dddd d MMMM"; sleep 0.6; screenshot Virtual-1 dates-own; expect "nor while it's typed" "$(date_settings)" '"dateTime": { "clock": "12h", "date": "dmy" }'
press_key $ENTER; sleep 1; expect "Enter: it's kept" "$(date_settings)" '"dateTime": { "clock": "12h", "date": "dddd d MMMM" }'; expect "still in the field" "$(focused)" "text: Ditt eget"

echo "== the week"
tab_to "toggle button: Veckan börjar på: *"; expect "Monday in Sweden" "$(focused)" "toggle button: Veckan börjar på: Måndag *"; press_key $SPACE $DOWN $ENTER; sleep 1; expect "choosing Sunday as the first day of the week is written in the config" "$(date_settings | grep -o '"weekStart.*')" '"weekStart": "sunday" }'
tab_to "switch: Veckonummer*"; press_key $SPACE; sleep 1; expect "no week numbers" "$(date_settings | grep -o '"weekN.*')" '"weekNumbers": false }'; press_key $SPACE; sleep 1; expect "again: the default isn't written" "$(date_settings | grep -c weekN)" 0
screenshot Virtual-1 dates-week; ostrobar settings close; sleep 0.5

echo "== the clock follows"
expect "12 hours on its tab" "$(tab_text clock 0.5 | grep -cE ': [0-9]+:[0-9]{2} [AP]M')" 1

echo "== and back"
ostrobar settings section dateTime; sleep 0.8; tab_to "toggle button: Klocka: *"; press_key $SPACE $UP $ENTER; sleep 1; expect "the language's: taken out" "$(date_settings | grep -c clock)" 0
tab_to "toggle button: Datum: *"; expect "one's own is still on" "$(focused)" "toggle button: Datum: Ditt eget"; press_key $SPACE $HOME_KEY $ENTER; sleep 1; expect "as before: taken out" "$(date_settings)" '"dateTime": { "weekStart": "sunday" }'
tab_to "toggle button: Veckan börjar på: *"; press_key $SPACE $UP $ENTER; sleep 1; expect "the last: nothing left of it" "$(grep -c dateTime "$CONFIG")" 0; expect "and the comment stays" "$(head -1 "$CONFIG")" "// mine"; ostrobar settings close; sleep 0.4
expect "24 hours again" "$(tab_text clock 0.5 | grep -cE ': [0-9]{2}:[0-9]{2}$')" 1

echo "== a pill in Python"
sed -i 's/"left": \["clock"\]/"left": ["clock", "pythonExample"]/' "$CONFIG"; sleep 2
# What the card says about when it last checked
python_pill_line() { ostrobar bar navTo pythonExample >/dev/null; sleep 0.5; press_key $DOWN; sleep 0.8; move_focus_to "$1"; press_key $ESC $ESC; sleep 0.3; }
checked_line=$(python_pill_line kollad); screenshot Virtual-1 dates-python; expect "the Python pill shows the time with 24 hours" "$(echo "$checked_line" | grep -cE ' [0-9]{2}:[0-9]{2}$')" 1

echo "== in American English"
sed -i 's/"sv"/"en"/' "$CONFIG"; sleep 1.5; ostrobar settings section dateTime; sleep 0.8; screenshot Virtual-1 dates-en
ostrobar settings close; sleep 0.4
sed -i 's|^// mine$|&\n{ "dateTime": { "clock": "12h" },|; /^{$/d' "$CONFIG"; sleep 2; checked_line=$(python_pill_line checked); echo "     $checked_line"; expect "12 hours in the Python pill too" "$(echo "$checked_line" | grep -cE ' [0-9]{1,2}:[0-9]{2} [AP]M$')" 1
expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$BAR_LOG" | cut -c1-150 | head -5
echo "$FAILED_COUNT failed"
