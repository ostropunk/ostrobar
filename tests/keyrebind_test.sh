#!/usr/bin/env bash
# Your keys file (keys.json, elements/KeyMap.qml): the bar made it at its start; a key moved in it holds
# at once. bar.right from → to n: with the keyboard on the bar (a top or bottom bar), a real → (ydotool)
# no longer moves, n does; put back, → moves again. vim on (keys.py): l moves; off: it doesn't. A card's own key that's no action (Home / End in
# the calendar) still reaches it; a card's own key moved in keys.json (calendar.next n → m) holds. A key in two actions shows the ⚠ (Config.problems:
# keys.py check), gone once it's put right. Where the bar runs with ydotoold (else: skipped). keys.json
# put back after.
#     tests/keyrebind_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
case "$(bar_edge "$(main_screen)")" in top|bottom) ;; *) echo "skip: a side bar (→ isn't along it)"; exit 0 ;; esac
K="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/keys.json"
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
[ -f "$K" ]; check "keys.json made at the bar's start ($K)" $?
[ -f "$K" ] || exit 1
keep=$(mktemp); cp "$K" "$keep"
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
put_back() { nav_off; cat "$keep" > "$K"; rm -f "$keep"; sleep 1.5; }
trap put_back EXIT
# an action's keys in keys.json (its part: the action's first word; as text: the comments stay)
set_keys() {
    python3 -I - "$SHELL_DIR/elements/scripts" "$K" "$1" "$2" <<'PY'
import json, sys
sys.path.insert(0, sys.argv[1])
import configtext
p = sys.argv[2]
new = configtext.set_member(open(p).read(), sys.argv[3].split(".")[0], sys.argv[3], json.loads(sys.argv[4]))     # (read before opening it to write)
open(p, "w").write(new)
PY
    sleep 1.5
}
here() { ipc bar navKey none; }
# which pill has the keyboard (the first word of what it says: its type)
pill_of() { echo "${1%% *}"; }
check_pill() { ipc bar pills | python3 -I -c 'import json, sys; sys.exit(0 if any(p["type"] == "configCheck" for p in json.load(sys.stdin)) else 1)'; }
press() { ydotool key "$1:1" "$1:0" >/dev/null; sleep 0.5; }    # (Linux key codes: → 106, n 49)
# the keyboard on the bar, at its first pill (← through the IPC: it sends the key itself, keys.json aside)
start() { rest; nav_off; ipc bar nav >/dev/null; sleep 0.6; for _ in $(seq 1 30); do ipc bar navKey left >/dev/null; done; sleep 0.3; }

start; a=$(here); press 106; b=$(here)
[ "$(pill_of "$a")" != "$(pill_of "$b")" ]; check "→ moves along the bar (the preset's keys)" $?
nav_off

set_keys bar.right '["n"]'
start; a=$(here); press 106; b=$(here)
[ "$(pill_of "$a")" = "$(pill_of "$b")" ]; check "bar.right set to n: → no longer moves ($b)" $?
press 49; c=$(here)
[ "$(pill_of "$a")" != "$(pill_of "$c")" ]; check "…n does ($c)" $?
nav_off

set_keys bar.right '["Right"]'
start; a=$(here); press 106; b=$(here)
[ "$(pill_of "$a")" != "$(pill_of "$b")" ]; check "put back: → moves again" $?
nav_off

# vim's keys (⚙'s "Vim keys", the installer): l moves along the bar, and not once they're off again
python3 -I "$SHELL_DIR/elements/scripts/keys.py" vim on; sleep 1.5
start; a=$(here); press 38; b=$(here)
[ "$(pill_of "$a")" != "$(pill_of "$b")" ]; check "vim on: l moves ($b)" $?
nav_off
python3 -I "$SHELL_DIR/elements/scripts/keys.py" vim off; sleep 1.5
start; a=$(here); press 38; b=$(here)
# (a letter may go into the pill's search field instead: the same pill, what it says changed)
[ "$(pill_of "$a")" = "$(pill_of "$b")" ]; check "vim off: l doesn't move ($b)" $?
nav_off

# a card's own keys that are no action still reach it (Home / End in the calendar's month: the week's
# first and last day), pressed for real (the IPC's navKey sends them past keys.json)
if grep -q '"calendar"' <<<"$(ipc bar pills)"; then
    rest; nav_off; ipc bar navTo calendar >/dev/null; sleep 0.8; press 28; sleep 1     # (Enter: into its card)
    press 102; h=$(here); press 107; e=$(here)
    [[ "$h" == calendar* && "$e" == calendar* && "$h" != "$e" ]]; check "in the calendar's card: Home and End move to different days ($h | $e)" $?
    # its own keys, from keys.json "calendar" (added there at the start: it's on the bar): n is the next
    # month; set to m, n does nothing and m moves
    python3 -I -c 'import json,sys; sys.path.insert(0, sys.argv[1]); import needs; sys.exit(0 if "calendar.next" in needs.loads(open(sys.argv[2]).read()).get("calendar", {}) else 1)' "$SHELL_DIR/elements/scripts" "$K"
    check "keys.json has the calendar's part (it's on the bar)" $?
    press 102; a=$(here); press 49; b=$(here)
    [ "$a" != "$b" ]; check "in the calendar's card: n, the next month ($b)" $?
    press 25; press 102; a=$(here)          # (p: back, Home: the week's first day again)
    set_keys calendar.next '["m"]'
    press 49; b=$(here); press 50; c=$(here)
    [ "$a" = "$b" ] && [ "$b" != "$c" ]; check "calendar.next set to m: n does nothing, m moves ($b | $c)" $?
    set_keys calendar.next '["n"]'
    nav_off; sleep 0.5
fi

had=1; check_pill || had=0
set_keys bar.back '["Escape", "Tab"]'
if [ $had = 0 ]; then
    for _ in $(seq 1 10); do check_pill && break; sleep 0.5; done
    check_pill; check "Tab in bar.back and bar.next: the ⚠ shows" $?
    set_keys bar.back '["Escape"]'
    for _ in $(seq 1 10); do check_pill || break; sleep 0.5; done
    ! check_pill; check "…put right: gone" $?
else
    echo "     (the ⚠ shows already, for something else: the keys' problem isn't checked)"
fi
exit $bad
