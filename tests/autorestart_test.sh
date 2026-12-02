#!/usr/bin/env bash
# With config "reload": "restart" (the default), a changed file makes the bar start again: a new process
# a moment later, which answers `ipc` (a hot reload could leave it saying "Not ready" for good). Several
# changes in a row end in one restart. Where the bar runs (the VM); the files are put back.
#     tests/autorestart_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
pid() { qs list --all 2>/dev/null | awk -v want="$SHELL_DIR/shell.qml" '/Process ID/ { p = $3 } /Config path/ { if ($3 == want) print p }'; }
restart >/dev/null 2>&1
before=$(pid); [ -n "$before" ] || { echo "FAIL no bar running"; exit 1; }
f="$SHELL_DIR/pills/clock/ClockPill.qml"; keep=$(mktemp); cp -p "$f" "$keep"
for i in 1 2 3; do printf '\n// autorestart_test %s\n' "$i" >> "$f"; sleep 0.3; done   # as an update writes files
bad=0; after=""
for _ in $(seq 1 30); do after=$(pid); [ -n "$after" ] && [ "$after" != "$before" ] && break; sleep 0.5; done
cat "$keep" > "$f"; touch -r "$keep" "$f"; rm -f "$keep"
if [ -z "$after" ] || [ "$after" = "$before" ]; then echo "FAIL the bar didn't start again"; bad=1; fi
sleep 4                                    # (the file put back: one more restart, which must settle too)
n=$(pid | wc -l); [ "$n" = 1 ] || { echo "FAIL $n bars running"; bad=1; }
out=""; for _ in $(seq 1 30); do out=$(ipc bar pills 2>&1 | grep '^\['); [ -n "$out" ] && break; sleep 0.5; done
[ -n "$out" ] || { echo "FAIL the bar doesn't answer ipc after the restart"; bad=1; }
[ "$bad" = 0 ] && echo "the bar restarts on a change"
exit "$bad"
