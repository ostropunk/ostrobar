# bash tests/vm/orca-pills.sh: what Orca says on the way through the bar's own pills, with the keyboard alone. Read it: it's for ears,
# not for a count. The weather and the departures come from the made-up examples, so no service is asked.
. "$(dirname "$0")/probe.sh"; trap 'stop_bar; pkill -x orca; rm -rf "${TEST_DIR:?}"' EXIT
command -v orca >/dev/null || { echo "Orca isn't installed"; exit 1; }
mkdir -p "$TEST_DIR/config/ostrobar/providers"; cp -r "$REPO"/examples/providers/* "$TEST_DIR/config/ostrobar/providers/"
write_config <<'C'
{ "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 },
  "bar": { "left": ["launcher", "clock", "calendar", { "weather": { "provider": "exampleWeather" } }, { "departures": { "provider": "exampleDepartures" } }],
           "right": ["system", "sound", "capture", "notification", "music", "settings", "power"] } }
C
start_bar; move_cursor 600 600; pkill -x orca; sleep 0.5; setsid orca --debug-file "$TEST_DIR/orca" >/dev/null 2>&1 & sleep 7
SPEECH_COUNT=$(grep -cE "SPEECH OUTPUT" "$TEST_DIR/orca")
print_new_speech() { sleep "${1:-0.9}"; grep -E "SPEECH OUTPUT" "$TEST_DIR/orca" | tail -n +$((SPEECH_COUNT + 1)) | sed -E "s/^.*SPEECH OUTPUT: '?//; s/'?\{'established.*//; s/^/      /"; SPEECH_COUNT=$(grep -cE "SPEECH OUTPUT" "$TEST_DIR/orca"); }
# walk_through_pill PILL [KEY…]: goes to the pill, opens its card, and presses the keys. Without any, it goes six steps down
walk_through_pill() {
    echo "== $1"; "$BIN" bar focusPill "$1" >/dev/null; print_new_speech; shift; echo "  Enter"; press_key $ENTER; print_new_speech 1.2
    for code in "${@:-$DOWN $DOWN $DOWN $DOWN $DOWN $DOWN}"; do for code in $code; do echo "  $code"; press_key $code; print_new_speech 0.6; done; done
    press_key $ESC $ESC; print_new_speech 0.3 >/dev/null
}
for pill in ${PILLS:-clock calendar weather departures system sound capture notification music settings power launcher}; do walk_through_pill $pill; done
