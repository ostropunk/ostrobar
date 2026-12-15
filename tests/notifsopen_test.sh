#!/usr/bin/env bash
# `notifs toggle` opens and closes the bell's card; `notifs reply` only opens it: with the card open
# already it stays (it closed: the signal called "open" toggled). Where the bar runs (the VM), with
# the bell on the bar. Do not disturb is on while it runs (no popup to answer in), then as before.
#     tests/notifsopen_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
ipc bar pills 2>/dev/null | grep -q '"notification"' || { echo "skip: no bell on the bar"; exit 0; }
command -v gdbus >/dev/null || { echo "skip: no gdbus"; exit 0; }
bad=0
shows() { ipc bar pills | python3 -I -c '
import json, sys
print("open" if any(p.get("pinned") for p in json.load(sys.stdin) if p["type"] == "notification") else "closed")'; }
check() { local s; s=$(shows); if [ "$s" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 ($s)"; bad=1; fi; }
N=org.freedesktop.Notifications
dnd=$(ipc notifs dndState); id=""
put_back() {
    [ "$(shows)" = open ] && ipc notifs toggle >/dev/null
    [ -n "$id" ] && gdbus call --session -d $N -o /org/freedesktop/Notifications -m $N.CloseNotification "$id" >/dev/null
    ipc notifs setDnd "$([ "$dnd" = on ] && echo true || echo false)" >/dev/null
    rest
}
trap put_back EXIT
rest
[ "$(shows)" = open ] && { ipc notifs toggle >/dev/null; sleep 1; }
ipc notifs setDnd true >/dev/null
id=$(timeout 10 gdbus call --session -d $N -o /org/freedesktop/Notifications -m $N.Notify \
    "ostrobar test" 0 "" "A question" "Answer me" '["inline-reply", "Reply"]' '{}' 0 | grep -o 'uint32 [0-9]*' | cut -d' ' -f2)
[ -n "$id" ] || { echo "FAIL the notification wasn't taken"; exit 1; }
sleep 1
ipc notifs toggle >/dev/null; sleep 1; check "toggle opens the card" open
ipc notifs reply >/dev/null;  sleep 1; check "reply with the card open: it stays" open
ipc notifs toggle >/dev/null; sleep 1; check "toggle closes it" closed
ipc notifs reply >/dev/null;  sleep 1; check "reply with it closed: it opens" open
exit $bad
