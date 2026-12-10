#!/usr/bin/env bash
# Do not disturb by IPC: `notifs dndState` reads it and changes nothing, `notifs setDnd true|false`
# sets it whatever it was (twice the same = the same), `notifs dnd` turns it over; each answers
# "on" or "off". Where the bar runs with the notification pill (the VM); put back as it was.
#     tests/dndipc_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
was=$(ipc notifs dndState 2>/dev/null)
[[ $was == on || $was == off ]] || { echo "FAIL notifs dndState answers \"on\" or \"off\": \"$was\""; exit 1; }
trap 'ipc notifs setDnd $([[ $was == on ]] && echo true || echo false) >/dev/null' EXIT
bad=0
# is <what> <got> <want>
is() { if [ "$2" = "$3" ]; then echo "ok   $1: $2"; else echo "FAIL $1: \"$2\", not \"$3\""; bad=1; fi; }

is "dndState again" "$(ipc notifs dndState)" "$was"
is "setDnd true" "$(ipc notifs setDnd true)" on
is "setDnd true again" "$(ipc notifs setDnd true)" on
is "dndState" "$(ipc notifs dndState)" on
is "dnd (turns it over)" "$(ipc notifs dnd)" off
is "dndState" "$(ipc notifs dndState)" off
is "setDnd false" "$(ipc notifs setDnd false)" off
is "setDnd false again" "$(ipc notifs setDnd false)" off
is "dnd (turns it over)" "$(ipc notifs dnd)" on
exit $bad
