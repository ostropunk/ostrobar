#!/usr/bin/env bash
# The capture card's last screenshot: shown while its file is there, and a moved or deleted file
# isn't asked for ("Cannot open" in the log). Where the bar runs (the VM), with the capture pill on
# the bar (else: skipped). Puts back the last-shot record it changes.
#     tests/lastshot_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"capture"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the capture pill isn't on the bar"; exit 0; }
is_open() { ipc bar pills | python3 -c "import json,sys; sys.exit(0 if any(p['type']=='capture' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
wait_for() { for _ in $(seq 1 10); do eval "$1" && return 0; sleep 0.5; done; return 1; }
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
rec=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot
keep=$(mktemp); had=0; [ -f "$rec" ] && { cp "$rec" "$keep"; had=1; }
dir=$(mktemp -d)
put_back() { is_open && ipc capture toggle >/dev/null; if [ $had = 1 ]; then cat "$keep" > "$rec"; else rm -f "$rec"; fi; rm -rf "$dir" "$keep"; }
trap put_back EXIT
mkdir -p "${rec%/*}"

# a shot that's there: the card loads it, no warning
magick -size 64x40 xc:'#6a8' "$dir/there.png"
printf '%s\n' "$dir/there.png" > "$rec"; sleep 0.5
from=$(log_lines)
ipc capture toggle >/dev/null
check "the card opens (capture toggle)" "wait_for is_open"
sleep 1.5
check "a shot that's there: no Cannot open" "! warnings_since $from | grep -q 'Cannot open'"
ipc capture toggle >/dev/null; wait_for '! is_open'

# the same record, the file deleted: the card opens without asking for it
rm -f "$dir/there.png"
from=$(log_lines)
ipc capture toggle >/dev/null
check "the card opens again" "wait_for is_open"
sleep 1.5
check "a deleted shot: no Cannot open" "! warnings_since $from | grep -q 'Cannot open'"
ipc capture toggle >/dev/null; wait_for '! is_open'
exit $bad
