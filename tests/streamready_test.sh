#!/usr/bin/env bash
# The capture card sees a stream address set up while the bar runs: none kept → the card offers setup;
# one stored (as scripts/setup.py does, in the keyring) → the card opened again offers "Go live" (it
# was checked once, at the start). Where the bar runs with an unlocked keyring (the VM); an address
# kept before is put back.
#     tests/streamready_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
had=$(secret-tool lookup service ostrobar-stream account default 2>/dev/null)
put_back() {
    [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null
    secret-tool clear service ostrobar-stream account default
    [ -z "$had" ] || printf %s "$had" | secret-tool store --label="ostrobar stream" service ostrobar-stream account default
}
trap put_back EXIT
golive=$(python3 -I - "$SHELL_DIR" "$(ipc lang get)" <<"PY"
import json, re, sys
f = f"{sys.argv[1]}/pills/capture/languages/{sys.argv[2]}.json"
print(json.loads(re.sub(r"^\s*//.*$", "", open(f).read(), flags=re.M))["text"]["go_live"])
PY
)
[ -n "$golive" ] || { echo "FAIL \"go live\" in the bar's language not found"; exit 1; }
seen() { ipc capture toggle; sleep 2; ipc bar nav >/dev/null; sleep .3; ipc bar navKey down >/dev/null; sleep .5
         ipc bar navAudit 2>/dev/null | grep -c -- "$golive"; ipc bar nav >/dev/null; ipc capture toggle; sleep 1; }
bad=0
secret-tool clear service ostrobar-stream account default
n=$(seen)
if [ "$n" = 0 ]; then echo "ok   none kept: setup offered, no \"$golive\""; else echo "FAIL none kept, yet \"$golive\""; bad=1; fi
printf 'rtmp://127.0.0.1/live/test' | secret-tool store --label="ostrobar stream test" service ostrobar-stream account default
sleep 1
n=$(seen)
if [ "$n" -ge 1 ]; then echo "ok   one stored meanwhile: \"$golive\" when the card opens again"; else echo "FAIL one stored meanwhile, still no \"$golive\""; bad=1; fi
exit $bad
