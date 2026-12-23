# bash tests/vm/dates.sh: ⚙'s page for dates and times: what it writes, and the clock saying it that way at once.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; systemctl --user stop "ostrobar-alarm-*" 2>/dev/null; rm -rf "${T:?}"' EXIT
# What the keyboard is on, with its present name. It moves away and back, so that the name is said again
still() { key $TAB; ydotool key 42:1 $TAB:1 $TAB:0 42:0; sleep 0.4; on; }
# Prints "dateTime" in the config
own() { grep -o '"dateTime": {[^}]*}' "$CONFIG"; }
TAB=15 SPACE=57 ENTER=28 UP=103 DOWN=108 FIRST=102 ESC=1
cat >"$CONFIG" <<'C'
// mine
{
    "language": "sv",
    "bar": { "left": ["clock"], "right": ["settings"] }
}
C
begin; listen
face() { o bar navTo clock >/dev/null; sleep 0.5; on; key $ESC; }

echo "== as the language has it"
o settings section dateTime; sleep 0.8; shot Virtual-1 dates-sv; ok "nothing's written by looking" "$(own)" ""
to "toggle button: Klocka: *"; ok "24 hours, with a star" "$(on | sed 's/[0-9][0-9]:[0-9][0-9]/T/')" "toggle button: Klocka: 24-timmars (T) *"

echo "== chosen"
# Wait for the next minute. The lists are then made again while the keyboard is in them.
sleep $((61 - 10#$(date +%S)))
key $SPACE $DOWN $ENTER; sleep 1; ok "12 hours" "$(own)" '"dateTime": { "clock": "12h" }'; ok "the keyboard's still on it" "$(still | sed 's/(.*)/(T)/')" "toggle button: Klocka: 12-timmars (T)"
to "toggle button: Datum: *"; ok "ISO when nothing's said" "$(on)" "toggle button: Datum: $(date +%F)"; key $SPACE $DOWN $ENTER; sleep 1; ok "day first" "$(own)" '"dateTime": { "clock": "12h", "date": "dmy" }'; ok "shown as it looks" "$(still)" "toggle button: Datum: $(date +%d/%m/%Y)"
shot Virtual-1 dates-chosen

echo "== a pattern of one's own"
key $SPACE $DOWN $DOWN $DOWN $DOWN $ENTER; sleep 0.8; ok "nothing's written yet" "$(own)" '"dateTime": { "clock": "12h", "date": "dmy" }'
to "text: Ditt eget"; wtype "dddd d MMMM"; sleep 0.6; shot Virtual-1 dates-own; ok "nor while it's typed" "$(own)" '"dateTime": { "clock": "12h", "date": "dmy" }'
key $ENTER; sleep 1; ok "Enter: it's kept" "$(own)" '"dateTime": { "clock": "12h", "date": "dddd d MMMM" }'; ok "still in the field" "$(on)" "text: Ditt eget"

echo "== the week"
to "toggle button: Veckan börjar på: *"; ok "Monday in Sweden" "$(on)" "toggle button: Veckan börjar på: Måndag *"; key $SPACE $DOWN $ENTER; sleep 1; ok "Sunday" "$(own | grep -o '"weekStart.*')" '"weekStart": "sunday" }'
to "switch: Veckonummer*"; key $SPACE; sleep 1; ok "no week numbers" "$(own | grep -o '"weekN.*')" '"weekNumbers": false }'; key $SPACE; sleep 1; ok "again: the default isn't written" "$(own | grep -c weekN)" 0
shot Virtual-1 dates-week; o settings close; sleep 0.5

echo "== the clock follows"
ok "12 hours on its tab" "$(face | grep -cE ': [0-9]+:[0-9]{2} [AP]M')" 1

echo "== and back"
o settings section dateTime; sleep 0.8; to "toggle button: Klocka: *"; key $SPACE $UP $ENTER; sleep 1; ok "the language's: taken out" "$(own | grep -c clock)" 0
to "toggle button: Datum: *"; ok "one's own is still on" "$(on)" "toggle button: Datum: Ditt eget"; key $SPACE $FIRST $ENTER; sleep 1; ok "as before: taken out" "$(own)" '"dateTime": { "weekStart": "sunday" }'
to "toggle button: Veckan börjar på: *"; key $SPACE $UP $ENTER; sleep 1; ok "the last: nothing left of it" "$(grep -c dateTime "$CONFIG")" 0; ok "and the comment stays" "$(head -1 "$CONFIG")" "// mine"; o settings close; sleep 0.4
ok "24 hours again" "$(face | grep -cE ': [0-9]{2}:[0-9]{2}$')" 1

echo "== a pill in Python"
sed -i 's/"left": \["clock"\]/"left": ["clock", "pythonExample"]/' "$CONFIG"; sleep 2
# What the card says about when it last checked
looked() { o bar navTo pythonExample >/dev/null; sleep 0.5; key $DOWN; sleep 0.8; reach "$1"; key $ESC $ESC; sleep 0.3; }
said=$(looked kollad); shot Virtual-1 dates-python; ok "24 hours" "$(echo "$said" | grep -cE ' [0-9]{2}:[0-9]{2}$')" 1

echo "== in American English"
sed -i 's/"sv"/"en"/' "$CONFIG"; sleep 1.5; o settings section dateTime; sleep 0.8; shot Virtual-1 dates-en
o settings close; sleep 0.4
sed -i 's|^// mine$|&\n{ "dateTime": { "clock": "12h" },|; /^{$/d' "$CONFIG"; sleep 2; said=$(looked checked); echo "     $said"; ok "12 hours in the Python pill too" "$(echo "$said" | grep -cE ' [0-9]{1,2}:[0-9]{2} [AP]M$')" 1
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
