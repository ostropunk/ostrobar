#!/usr/bin/env bash
# ⚙ → Automations keeps Tab's place through an edit: Enter on an automation's "cloudy" chip saves at
# once, and Tab then goes on to "fog" beside it (every edit used to make every automation's card anew,
# and Tab started again at the top of the page). Where the bar runs (the VM); its config put back.
#     tests/automationtab_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C=${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json
cp "$C" /tmp/automationtab-config.json
was=$(ipc theme get)        # (the automations below may switch the variant while they're in)
put_back() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; cp /tmp/automationtab-config.json "$C"; rm -f /tmp/automationtab-config.json; sleep 2; ipc theme set "$was" >/dev/null; }
trap put_back EXIT
python3 -I - "$C" <<"PY"
import re, sys
p = sys.argv[1]; s = open(p).read()
s = re.sub(r'\n    "automations": \[.*?\],', '', s, count=1, flags=re.S)
s = re.sub(r"^\{", '{\n    "automations": [ { "from": "18:00", "to": "07:00", "variant": "dark" }, { "variant": "light" } ],', s, count=1)
open(p, "w").write(s)
PY
sleep 4
# the chips' words in the bar's language
IFS=$'\t' read -r cloudy fog < <(python3 -I - "$SHELL_DIR" "$(ipc lang get)" <<"PY"
import json, re, sys
f = f"{sys.argv[1]}/pills/settings/languages/{sys.argv[2]}.json"
t = json.loads(re.sub(r"^\s*//.*$", "", open(f).read(), flags=re.M))
t = t["text"]
print(t["cloudy"] + "\t" + t["fog"])
PY
)
[ -n "$cloudy" ] && [ -n "$fog" ] || { echo "FAIL the words \"cloudy\" and \"fog\" in the bar's language not found"; exit 1; }
says() { sed 's/.* says "//; s/".*//'; }
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null
ipc settings section automations >/dev/null; sleep 1.2; ipc bar nav >/dev/null; sleep 0.4
at=""
for _ in $(seq 1 80); do at=$(ipc bar navKey tab | says); [[ $at == "$cloudy"* ]] && break; done
[[ $at == "$cloudy"* ]] || { echo "FAIL no \"$cloudy\" chip found on the Automations page"; exit 1; }
before=$(ipc bar navKey tab | says)
ipc bar navKey backtab >/dev/null
ipc bar navKey enter >/dev/null; sleep 1.5
after=$(ipc bar navKey tab | says)
bad=0
if [[ $before == "$fog"* && $after == "$fog"* ]]; then echo "ok   after an edit Tab goes on from it: \"$after\""
else echo "FAIL after an edit Tab goes to \"$after\", not \"$before\" (beside the chip)"; bad=1; fi
saved=$(python3 -I -c 'import json,re,sys; s=open(sys.argv[1]).read(); print(json.dumps(json.loads(re.sub(r"^\s*//.*$","",s,flags=re.M))["automations"][0].get("weather")))' "$C")
if [ "$saved" = '"cloudy"' ]; then echo "ok   the edit saved: weather $saved"; else echo "FAIL the edit not saved: weather $saved"; bad=1; fi
exit $bad
