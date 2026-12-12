#!/usr/bin/env bash
# Share, a parcel from outside while "Where should this go?" is still open (review 2026-12-09): parcel A
# sent and left unanswered, then B → B is asked about too, in the SAME notification (it replaces A's
# question: notify-send -r), not dropped without a word. Watches the Notify calls on the session bus
# (dbus-monitor). Needs a Share type with two takers and dbus-monitor (else: skipped).
#     tests/sharequeue_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
command -v dbus-monitor >/dev/null || { echo "skip: needs dbus-monitor"; exit 0; }
type=""
for t in text/uri-list text/calendar picture geo; do [ "$(ipc share targets "$t" | grep -c .)" -ge 2 ] && { type=$t; break; }; done
[ -n "$type" ] || { echo "skip: no Share type with two takers on this bar"; exit 0; }
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
mon=$(mktemp)
put_back() { rm -f "$mon"; pgrep -x dunst >/dev/null && { dunstctl close-all; dunstctl history-clear; }; ipc notifs clear >/dev/null 2>&1; }
trap put_back EXIT
timeout 8 dbus-monitor --session "type='method_call',interface='org.freedesktop.Notifications',member='Notify'" > "$mon" 2>/dev/null &
sleep 0.5
ipc share send "$type" "parcel A data" "parcel-A" >/dev/null; sleep 1.5
ipc share send "$type" "parcel B data" "parcel-B" >/dev/null; sleep 1.5
ipc share send "$type" "parcel C data" "parcel-C" >/dev/null; sleep 3
wait
grep -q 'parcel-A' "$mon"; check "A asked about ($type)" $?
grep -q 'parcel-B' "$mon"; check "B, sent while A's question was open: asked about too" $?
grep -q 'parcel-C' "$mon"; check "C after it: asked about as well" $?
# the replaces_id of each Notify call (the 2nd argument): A's 0, the later ones A's id (one notification)
ids=$(awk '/member=Notify/{n=1; next} n==1 && /uint32/{print $2; n=0}' "$mon" | tr '\n' ' ')
read -r a b c rest <<<"$ids"
[ "$a" = 0 ] && [ "${b:-0}" -gt 0 ] && [ "$c" = "$b" ] && [ -z "$rest" ]; check "one notification: B and C replace A's (replaces_id: $ids)" $?
exit $bad
