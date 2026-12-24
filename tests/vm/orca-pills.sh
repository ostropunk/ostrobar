# bash tests/vm/orca-pills.sh: what Orca says on the way through the bar's own pills, with the keyboard alone. Read it: it's for ears,
# not for a count. The weather and the departures come from the made-up examples, so no service is asked.
. "$(dirname "$0")/probe.sh"; trap 'end; pkill -x orca; rm -rf "${T:?}"' EXIT
command -v orca >/dev/null || { echo "Orca isn't installed"; exit 1; }
mkdir -p "$T/config/ostrobar/providers"; cp -r "$REPO"/examples/providers/* "$T/config/ostrobar/providers/"
config <<'C'
{ "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 },
  "bar": { "left": ["launcher", "clock", "calendar", { "weather": { "provider": "exampleWeather" } }, { "departures": { "provider": "exampleDepartures" } }],
           "right": ["system", "sound", "capture", "notification", "music", "settings", "power"] } }
C
begin; point 600 600; pkill -x orca; sleep 0.5; setsid orca --debug-file "$T/orca" >/dev/null 2>&1 & sleep 7
SAID=$(grep -cE "SPEECH OUTPUT" "$T/orca")
say() { sleep "${1:-0.9}"; grep -E "SPEECH OUTPUT" "$T/orca" | tail -n +$((SAID + 1)) | sed -E "s/^.*SPEECH OUTPUT: '?//; s/'?\{'established.*//; s/^/      /"; SAID=$(grep -cE "SPEECH OUTPUT" "$T/orca"); }
# walk PILL [KEY…]: goes to the pill, opens its card, and presses the keys. Without any, it goes six steps down
walk() {
    echo "== $1"; "$BIN" bar navTo "$1" >/dev/null; say; shift; echo "  Enter"; key $ENTER; say 1.2
    for one in "${@:-$DOWN $DOWN $DOWN $DOWN $DOWN $DOWN}"; do for one in $one; do echo "  $one"; key $one; say 0.6; done; done
    key $ESC $ESC; say 0.3 >/dev/null
}
for pill in ${PILLS:-clock calendar weather departures system sound capture notification music settings power launcher}; do walk $pill; done
