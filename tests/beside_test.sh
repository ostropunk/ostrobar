#!/usr/bin/env bash
# A card opened from another card keeps that one open (elements/CardGrab.qml, Popover.openBeside): the
# departures card open, a trip sent to the map (Share, GPX) opens the map beside it, departures keeping
# the grab; departures closed leaves the map open, which then closes as usual. Where the bar runs (the VM), with the map
# and departures on the bar (else: skipped).
#     tests/beside_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
is_open() { ipc bar pills | python3 -c "import json,sys; sys.exit(0 if any(p['type']=='$1' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
wait_for() { for _ in $(seq 1 10); do eval "$1" && return 0; sleep 0.5; done; return 1; }
pills=$(ipc bar pills 2>/dev/null)
if ! grep -q '"atlas"' <<<"$pills" || ! grep -q '"departures"' <<<"$pills"; then
    echo "skip: the map or departures isn't on the bar"; exit 0
fi
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
ipc departures toggle >/dev/null
check "departures open" "wait_for 'is_open departures'"
ipc share send application/gpx+xml '<gpx><trk><name>14</name><trkseg><trkpt lat="59.331" lon="18.06"><name>A</name></trkpt><trkpt lat="59.32" lon="18.07"><name>B</name></trkpt></trkseg></trk></gpx>' "Test trip" >/dev/null
check "a trip sent to the map opens it" "wait_for 'is_open atlas'"
sleep 1                                    # (Hyprland clears the first card's grab a moment later)
check "…and departures stays open beside it" "is_open departures"
ipc departures toggle >/dev/null
check "departures closed by itself" "wait_for '! is_open departures'"
sleep 1
check "…and the map is still open (it has the grab now)" "is_open atlas"
wtype -k Escape
check "the map has the keyboard: Esc closes it"  "wait_for '! is_open atlas'"
exit $bad
