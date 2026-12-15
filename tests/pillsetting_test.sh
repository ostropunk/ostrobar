#!/usr/bin/env bash
# Changing a pill's setting in ⚙ → Pills keeps the keyboard where it was (every write made the whole page
# anew, and the keyboard fell back to the list of sections): a switch pressed twice by the keyboard is
# off and on again in config.json, the rest of the file as it was; the same for an extra, a
# background-services chip and a drop-down. ⚙ stays open when the pill is in its own row (it closed itself:
# the row was made anew). A number field keeps to what's set. The keyboard's IPC, and
# wtype for the field (the VM, never a desktop in use); config.json put back.
#     tests/pillsetting_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C=$(readlink -f ~/.config/ostrobar/config.json); B=$(mktemp)
[ -s "$C" ] || { echo "skip: no config.json of your own"; exit 0; }
cp "$C" "$B"
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }
put_back() { nav_off; ipc settings close >/dev/null; cat "$B" > "$C"; rm -f "$B"; rest; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
# what a stop is called, without its state: … says "Preview on hover, on" → Preview on hover
called() { local s="${1##* says \"}"; s="${s%\"}"; s="${s%, on}"; s="${s%, off}"; echo "${s%%: *}"; }
# tab from the top of the page to the first stop called something with $1; what it is in $at
to() {
    nav_off; ipc bar nav >/dev/null; sleep 0.5
    for _ in $(seq 1 80); do at=$(ipc bar navKey tab); [[ "$at" == *"$1"* ]] && return 0; done
    echo "FAIL no stop \"$1\" on the page"; bad=1; return 1
}
still() { [ "$(called "$at")" = "$(called "$now")" ]; check "$1: the keyboard is still there ($now)" $?; }
press() { for k in "$@"; do ipc bar navKey "$k" >/dev/null; sleep 0.4; done; sleep 1.2; now=$(ipc bar navKey none); }

cat > "$C" <<'J'
{
    // mine stays
    "language": "en",
    "extras": {},
    "bar": { "left": ["workspaces"], "center": ["clock"], "right": ["calendar", "settings"] }
}
J
start=$(cat "$C"); sleep 3; rest; l=$(log_lines)
ipc settings section pills >/dev/null; sleep 2

if to "in OnOff_"; then
    press enter
    grep -q '"workspaces": { "[a-zA-Z]*": \(true\|false\) }' "$C"; check "a switch: written into the pill's entry" $?
    still "a switch"
    press enter
    [ "$(cat "$C")" = "$start" ]; check "pressed again: config.json as it was" $?
    still "a switch again"
fi
if to "Extra, on"; then press enter; grep -q '"extras": { ".*": true }' "$C"; check "an extra: written" $?; still "an extra"; fi
if to "Add only the background services"; then press enter; grep -q '"services": \[' "$C"; check "background services: written" $?; still "background services"; fi
# a drop-down (how a card opens): its pill is made again, the page isn't
if to "Opens as"; then press enter down enter; grep -q '"opensAs": "card"' "$C"; check "a drop-down: written" $?; still "a drop-down"; fi
# a number typed in: a typo goes back to what's set, a number is written, and the field still follows the
# file after that (a value put back by hand stopped it). The keys go to the bar: it has the keyboard
if command -v wtype >/dev/null && to 'says "Alarm before'; then
    # (Enter first: with an input method the first key only gives the field the keyboard)
    typed() { ipc bar navKey enter >/dev/null; sleep 0.4; wtype -M ctrl a -m ctrl; sleep 0.2; wtype "$1"; sleep 0.2; wtype -k Return; sleep 1.5; }
    field() { to 'says "Alarm before' >/dev/null; sed 's/.*field="\([^"]*\)".*/\1/' <<<"$at"; }
    typed 1x; [ "$(field)" = "" ] && ! grep -q alarmBefore "$C"; check "a field: a typo isn't kept" $?
    to 'says "Alarm before'; typed 20; grep -q '"alarmBefore": 20' "$C"; check "a field: a number written" $?
    [[ "$(ipc bar navKey none)" == settings\ * ]]; check "⚙ stays open, the pill in its own row" $?
    to 'says "Alarm before'; ipc bar navKey enter >/dev/null; sleep 0.4; wtype -M ctrl a -m ctrl; sleep 0.2; wtype 30; sleep 0.2; wtype -k Escape; sleep 1.5
    f=$(ipc bar navKey none); [[ "$f" == *" card "*'field="20"'* ]] && grep -q '"alarmBefore": 20' "$C"; check "a field: Esc puts back what was there, and is out of it ($f)" $?
    python3 -I - "$C" <<'P'
import sys
t = open(sys.argv[1]).read(); open(sys.argv[1], "w").write(t.replace('"alarmBefore": 20', '"alarmBefore": 25'))
P
    sleep 2.5; f=$(field); [ "$f" = 25 ]; check "a field: follows config.json after that ($f)" $?
fi
w=$(warnings_since "$l" | grep -i "pills/settings\|TypeError\|ReferenceError" | head -3)
[ -z "$w" ]; check "nothing in the log ${w}" $?
exit $bad
