#!/usr/bin/env bash
# Departures asks its provider only when needed: with a fresh board on the bar and no reminder,
# a minute passes without a fetch, and opening the card on it fetches nothing (it asked
# every 30 s – 3 min, and at every opening). Fetches are counted by watching for departures.py's
# "departures" runs. A mouse move from ydotool first, so the session isn't idle (that would pass it
# for the wrong reason). On the made-up board (lib.sh dummy_departures): no real provider is asked.
# Needs the departures pill on the bar and ydotoold (else: skipped).
#     tests/depfetch_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
grep -q '"departures"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the departures pill isn't on the bar"; exit 0; }
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
pinned() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='departures' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
put_back() { pinned && ipc departures toggle >/dev/null; dummy_departures off; rest; }
trap put_back EXIT
dummy_departures on
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
# the board fetches started within $1 seconds (each run's pid once)
fetches() {
    local end=$(( $(date +%s) + $1 )) seen=" "
    while [ "$(date +%s)" -lt "$end" ]; do
        for p in $(pgrep -f "departures.py [a-z]+ departures --stop"); do
            [[ "$seen" == *" $p "* ]] || seen="$seen$p "
        done
        sleep 0.1
    done
    echo $(( $(wc -w <<<"$seen") ))
}
ydotool mousemove -x 40 -y 40 >/dev/null; ydotool mousemove -x -40 -y -40 >/dev/null   # (not idle)
pinned && ipc departures toggle >/dev/null
# a fresh board first: wait for the fetch a new bar makes, or ask for one (the card's ↻ does the same)
first=$(fetches 12)
echo "(at the start: $first fetches)"

n=$(fetches 65)
[ "$n" = 0 ]; check "a fresh board on the bar, no reminder: no fetch in 65 s (got $n)" $?
ydotool mousemove -x 40 -y 40 >/dev/null; ydotool mousemove -x -40 -y -40 >/dev/null
ipc departures toggle >/dev/null
n=$(fetches 8)
[ "$n" = 0 ]; check "the card opened on a board under 2 minutes old: no fetch (got $n)" $?
exit $bad
