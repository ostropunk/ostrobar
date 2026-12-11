#!/usr/bin/env bash
# A departure's reminder by the keyboard (Super+B, through the IPC): Enter on 🔔 opens its choice and
# the keyboard lands on the first one ("notify"), not the card's top (🔔 hides while you choose);
# Enter there sets the reminder and lands back on 🔔, which now offers to take it away; Enter takes
# it away. The board fetched while choosing (and the clock's ticks) keeps the choice open; opened by
# the keyboard it has no timeout, and Esc closes it. On the made-up board (dummy_departures, tests/lib.sh:
# no provider's service is asked). Needs the departures pill on the bar (else: skipped).
#     tests/depbell_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"departures"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the departures pill isn't on the bar"; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1"; }
remind=$(say departures.remind_me); remove=$(say departures.remove_the_reminder); notify=$(say departures.notify)
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
pinned() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='departures' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
said() { local o; o=$(ipc bar navKey none); echo "${o##* says }"; }
set_one=0
put_back() { [ "$set_one" = 1 ] && [[ "$(said)" == *"$remove"* ]] && ipc bar navKey enter >/dev/null; nav_off; pinned && ipc departures toggle >/dev/null; dummy_departures off; }
trap put_back EXIT
dummy_departures on        # a made-up board (tests/departures_dummy.py): no real provider is asked
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

nav_off; ipc bar navTo departures >/dev/null; ipc bar navKey enter >/dev/null; sleep 1
# the 4th 🔔 (or the last there is): the first is the departure you can only just make, and its 🔔
# may go away while the test runs (then the keyboard moves on, rightly)
found=0
for _ in $(seq 1 140); do      # (the lines and walk time folded out: ~45 stops before the first 🔔)
    o=$(ipc bar navKey tab)
    [[ "$o" == *"$remind"* ]] && { found=$((found + 1)); [ "$found" = 4 ] && break; }
done
if [ "$found" -gt 0 ] && [ "$found" -lt 4 ]; then     # fewer: back to the last one
    for _ in $(seq 1 140); do o=$(ipc bar navKey backtab); [[ "$o" == *"$remind"* ]] && break; done
fi
[ "$found" -gt 0 ] || { echo "skip: no departure with a 🔔 on the board"; exit 0; }
bell=$(said)
ipc bar navKey enter >/dev/null; sleep 0.6
now=$(said)
[[ "$now" == *"$notify"* ]]; check "Enter on 🔔: the keyboard on the choice ($now)" $?
# the board fetched while choosing: its rows are made anew (and every second's countdown made them
# all anew once): the choice stays open, the keyboard on it
ipc departures refresh >/dev/null; sleep 2.5
now=$(said)
[[ "$now" == *"$notify"* ]]; check "the board fetched meanwhile: still on the choice ($now)" $?
ipc bar navKey enter >/dev/null; sleep 0.8; set_one=1
now=$(said)
[[ "$now" == *"$remove"* ]]; check "Enter on the choice: the reminder set, the keyboard back on 🔔 ($now)" $?
ipc bar navKey enter >/dev/null; sleep 0.8
now=$(said)
[[ "$now" == "$bell" ]]; check "Enter on 🔔 again: the reminder taken away ($now)" $?
set_one=0
# opened by the keyboard: no timeout (a mouse's closes after 6 s); Esc closes it, back on 🔔
ipc bar navKey enter >/dev/null; sleep 7
now=$(said)
[[ "$now" == *"$notify"* ]]; check "opened by the keyboard: still open after 7 s ($now)" $?
ipc bar navKey esc >/dev/null; sleep 0.6
now=$(said)
[[ "$now" == "$bell" ]]; check "Esc: the choice closed, the keyboard on 🔔 ($now)" $?
exit $bad
