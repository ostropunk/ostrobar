#!/usr/bin/env bash
# A departure's reminder by the keyboard (Super+B, through the IPC): Enter on 🔔 opens its choice and
# the keyboard lands on the first one ("notify"), not the card's top (🔔 hides while you choose);
# Enter there sets the reminder and lands back on 🔔, which now offers to take it away; Enter takes
# it away. Needs the departures pill on the bar with a departure that has a 🔔 (else: skipped).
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
put_back() { [ "$set_one" = 1 ] && [[ "$(said)" == *"$remove"* ]] && ipc bar navKey enter >/dev/null; nav_off; pinned && ipc departures toggle >/dev/null; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

nav_off; ipc bar navTo departures >/dev/null; ipc bar navKey enter >/dev/null; sleep 1
found=0
for _ in $(seq 1 60); do
    o=$(ipc bar navKey tab)
    [[ "$o" == *"$remind"* ]] && { found=1; break; }
done
[ "$found" = 1 ] || { echo "skip: no departure with a 🔔 on the board"; exit 0; }
bell=$(said)
ipc bar navKey enter >/dev/null; sleep 0.6
now=$(said)
[[ "$now" == *"$notify"* ]]; check "Enter on 🔔: the keyboard on the choice ($now)" $?
ipc bar navKey enter >/dev/null; sleep 0.8; set_one=1
now=$(said)
[[ "$now" == *"$remove"* ]]; check "Enter on the choice: the reminder set, the keyboard back on 🔔 ($now)" $?
ipc bar navKey enter >/dev/null; sleep 0.8
now=$(said)
[[ "$now" == "$bell" ]]; check "Enter on 🔔 again: the reminder taken away ($now)" $?
set_one=0
exit $bad
