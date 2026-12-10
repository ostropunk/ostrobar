#!/usr/bin/env bash
# A word starting with h or l typed while the keyboard is on the bar goes into the peek's search field
# (the launcher's): without keyboardVim, h and l are letters, not moves to the next pill. Keys from
# ydotool (a real keyboard to Hyprland). Needs the launcher on the bar, keyboardPeek on, keyboardVim
# off and a running ydotoold (else: skipped).
#     tests/peektype_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
grep -q '"launcher"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the launcher isn't on the bar"; exit 0; }
cfg=$(cat "${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json" 2>/dev/null)
grep -q '"keyboardVim": *true' <<<"$cfg" && { echo "skip: keyboardVim is on (h / l are arrows then)"; exit 0; }
grep -q '"keyboardPeek": *false' <<<"$cfg" && { echo "skip: keyboardPeek is off"; exit 0; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
is_open() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='launcher' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
put_back() { nav_off; is_open && ipc launcher toggle >/dev/null; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

rest; nav_off
for word in hello lamp; do
    ipc bar navTo launcher >/dev/null; sleep 1
    ydotool type -d 40 "$word" >/dev/null; sleep 0.8
    now=$(ipc bar navKey none)
    # (with an input method the first letter only gives the field the keyboard)
    [[ "$now" == launcher* && "$now" == *field=\"*"${word:1}"\"* ]]; check "\"$word\" typed from the bar goes into the launcher's search ($now)" $?
    ydotool key 29:1 30:1 30:0 29:0 14:1 14:0 >/dev/null; sleep 0.3      # (Ctrl+A, Backspace: the search empty again)
    nav_off; is_open && ipc launcher toggle >/dev/null; sleep 0.5
done
exit $bad
