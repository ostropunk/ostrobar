#!/usr/bin/env bash
# The map's looked-up name belongs to the place it was asked for: a place sent without a name
# (its name looked up by the stand-in, lib.sh standin: a made-up name 1.5 s late), then a named one;
# the late answer doesn't rename the second (it was "B with A's name"). No real service is asked.
# Needs the atlas pill on the bar (else: skipped).
#     tests/atlasname_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"atlas"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the atlas pill isn't on the bar"; exit 0; }
pinned() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='atlas' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
was_open=0; pinned && was_open=1
put_back() { standin off pills/atlas/scripts/atlas.py; [ "$was_open" = 0 ] && pinned && ipc atlas toggle >/dev/null; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

# (a little off each time: no lookup kept from an earlier run)
off=$(( RANDOM % 900 + 100 ))1
standin on pills/atlas/scripts/atlas.py
ipc atlas open "geo:59.3$off,18.0$off" >/dev/null                      # A: no name, so it's looked up
for _ in $(seq 1 50); do pgrep -f "atlas.py reverse" >/dev/null && break; sleep 0.2; done
pgrep -f "atlas.py reverse" >/dev/null || { echo "FAIL A's name was never looked up"; exit 1; }
ipc atlas open "geo:57.7$off,11.9$off?q=Testplats" >/dev/null           # B: named
sleep 1
for _ in $(seq 1 80); do pgrep -f "atlas.py reverse" >/dev/null || break; sleep 0.5; done
sleep 1
now=$(ipc atlas place)
[ "${now%%$'\t'*}" = Testplats ]; check "B keeps its own name after A's late answer ($now)" $?
exit $bad
