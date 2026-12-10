#!/usr/bin/env bash
# `ipc call automations now` says "no automation now" when no automation's time is now, and names it
# when one's is; the season and weather follow in both. A do-not-disturb automation two hours ahead,
# then one around now, written into the config (put back after).
# Where the bar runs (the VM): it changes the config.
#     tests/automationsnow_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
trap 'cp "$keep" "$C"; rm -f "$keep"' EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

# automations <from-offset-h> <to-offset-h>: one dnd automation in the config, its times from now; the answer
automations() {
    python3 -I - "$SHELL_DIR/elements/scripts" "$C" "$1" "$2" <<'EOF'
import json, sys, datetime
sys.path.insert(0, sys.argv[1])
import configtext                   # (the config has comments: changed as text)
p, a, b = sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
now = datetime.datetime.now()
at = lambda h: (now + datetime.timedelta(hours=h)).strftime("%H:%M")
t = open(p).read()
t = configtext.without_key(t, "automationsOn")
t = configtext.set_key(t, "automations", json.dumps([{ "from": at(a), "to": at(b), "dnd": True }]))
open(p, "w").write(t)
EOF
    sleep 3; ipc automations now
}

later=$(automations 2 3); echo "     two hours ahead: $later"
[[ "$later" == "no automation now ("*")" ]]; check "no automation's time: \"no automation now\", then the season" $?
around=$(automations -1 1); echo "     around now: $around"
[[ "$around" == "dnd on until "*" (automation 1) ("*")" ]]; check "an automation's time: it, then the season" $?
cp "$keep" "$C"; sleep 3
exit $bad
