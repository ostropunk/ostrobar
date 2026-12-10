#!/usr/bin/env bash
# A Python pill's card keeps its items when the script sends a new state (each line is the whole
# state): the keyboard stays on the button it pressed and on the slider it moved (they were made
# again, the keyboard's place lost, a slider let go mid-drag). Needs pythonExample on the bar
# (else: skipped); keyboard navigation through the IPC only.
#     tests/pythonrows_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"pythonExample"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: pythonExample isn't on the bar"; exit 0; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
trap 'nav_off' EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

nav_off; ipc bar navTo pythonExample >/dev/null; ipc bar navKey enter >/dev/null; sleep 1
# the last stop: the "Check again" button; pressing it makes the script send a new state
at=$(ipc bar navKey down); for _ in $(seq 1 20); do n=$(ipc bar navKey down); [ "$n" = "$at" ] && break; at=$n; done
[[ "$at" == *button@* ]] || { echo "FAIL the card's last stop is a button: $at"; exit 1; }
ipc bar navKey enter >/dev/null; sleep 1.5
now=$(ipc bar navKey none)
[[ "$now" == *button@* && "${now##* #}" == "${at##* #}" ]]; check "after a new state the keyboard is still on the button ($now)" $?

# up to the slider; move it: the script answers with a new state, the slider stays the one in use
for _ in 1 2 3 4 5 6; do at=$(ipc bar navKey up); [[ "$at" == *slider=* ]] && break; done
[[ "$at" == *slider=* ]] || { echo "FAIL no slider above the button: $at"; exit 1; }
was=${at#*slider=}; was=${was%% *}
moved=$(ipc bar navKey left); sleep 1.5
to=${moved#*slider=}; to=${to%% *}
now=$(ipc bar navKey none)
[[ "$now" == *slider=* ]]; check "after a new state the keyboard is still on the slider ($now)" $?
[ "$to" != "$was" ]; check "the slider moved ($was → $to)" $?
ipc bar navKey right >/dev/null; sleep 0.5        # (put it back: the script keeps it until a restart)
exit $bad
