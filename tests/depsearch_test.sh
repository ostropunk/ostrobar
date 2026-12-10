#!/usr/bin/env bash
# A stop search typed on while the first is still coming (network slowed 1.5 s, tc netem): the first
# one's results never show once the newer query is typed, and the results end as the newer one's
# (a Process given a new command finishes its old run first: "Slussen" showed, then "Odenplan").
# Keys from ydotool. Needs the departures pill (SL) on the bar, tc and sudo without a password (the
# VM) and ydotoold (else: skipped).
#     tests/depsearch_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
grep -q '"departures"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the departures pill isn't on the bar"; exit 0; }
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
command -v tc >/dev/null && sudo -n true 2>/dev/null || { echo "skip: needs tc and sudo without a password"; exit 0; }
dev=$(ip route show default | awk '{print $5; exit}')
[ -n "$dev" ] || { echo "skip: no network"; exit 0; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
pinned() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='departures' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
slow_off() { sudo -n tc qdisc del dev "$dev" root 2>/dev/null; }
put_back() { slow_off; ydotool key 1:1 1:0 >/dev/null; sleep 0.3; nav_off; pinned && ipc departures toggle >/dev/null; }
trap put_back EXIT
searching() { pgrep -f "departures.py .* search" >/dev/null; }
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

# the card's stop search: its field, by the keyboard
nav_off; ipc bar navTo departures >/dev/null; ipc bar navKey enter >/dev/null; sleep 1
find=$(python3 -I "$SHELL_DIR/elements/scripts/language.py" say departures.find_a_stop)     # (its button, in the bar's language)
for _ in $(seq 1 12); do [[ "$(ipc bar navKey tab)" == *"$find"* ]] && break; done
ipc bar navKey enter >/dev/null; sleep 1
for _ in $(seq 1 6); do [[ "$(ipc bar navKey none)" == *field=* ]] && break; ipc bar navKey tab >/dev/null; done
[[ "$(ipc bar navKey none)" == *field=* ]] || { echo "FAIL no stop search field: $(ipc bar navKey none)"; exit 1; }

sudo -n tc qdisc add dev "$dev" root netem delay 1500ms || { echo "skip: tc netem refused"; exit 0; }
ydotool type -d 40 "xSlussen" >/dev/null          # (with an input method the first letter only gives the field the keyboard)
for _ in $(seq 1 30); do searching && break; sleep 0.2; done
searching || { echo "FAIL the first search never started"; exit 1; }
ydotool key 29:1 30:1 30:0 29:0 >/dev/null; ydotool type -d 40 "Odenplan" >/dev/null
sleep 1; slow_off
stale=0
for _ in $(seq 1 80); do                            # (until no search runs, then a moment more)
    ipc bar navAudit | grep -q "^Slussen" && stale=1
    searching || break; sleep 0.3
done
sleep 1.5; ipc bar navAudit | grep -q "^Slussen" && stale=1
[ "$stale" = 0 ]; check "the first search's results never show once the newer query is typed" $?
ipc bar navAudit | grep -q "^Odenplan"; check "the results are the newer query's (Odenplan)" $?
exit $bad
