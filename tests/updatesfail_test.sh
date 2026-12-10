#!/usr/bin/env bash
# The updates pill shows when its last check failed (⚠, the error on its card), not only when there
# are updates: a check's file with an error and nothing pending is written in, the pill must be on
# the bar; then the file is put back. Needs the updates pill on the bar (else: skipped).
#     tests/updatesfail_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"updates"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the updates pill isn't on the bar"; exit 0; }
f=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/updates.json
keep=$(mktemp); had=0; [ -f "$f" ] && { cat "$f" > "$keep"; had=1; }
put_back() { if [ "$had" = 1 ]; then cat "$keep" > "$f"; else rm -f "$f"; fi; rm -f "$keep"; }
trap put_back EXIT
shown() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='updates' and p.get('width',0)>0 for p in json.load(sys.stdin)) else 1)"; }
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

mkdir -p "$(dirname "$f")"
printf '{"checked": %s, "repo": [], "aur": [], "helper": "", "errors": ["checkupdates: test"]}\n' "$(date +%s000)" > "$f"
sleep 1.5
shown; check "a failed check with nothing pending: the pill shows" $?
printf '{"checked": %s, "repo": [], "aur": [], "helper": "", "errors": []}\n' "$(date +%s000)" > "$f"
sleep 1.5
! shown; check "a check that went well with nothing pending: hidden" $?
exit $bad
