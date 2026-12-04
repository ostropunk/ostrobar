#!/usr/bin/env bash
# With config "reload": "restart" (the default), a changed file makes the bar start again: a new process
# a moment later, which answers `ipc` (a hot reload could leave it saying "Not ready" for good). Several
# changes in a row end in one restart. With config "watchCommits" (a developer's), a new commit in the bar's
# checkout restarts it too, with no file
# changed (git writes a merge's files as new ones, which Quickshell's watcher can miss): an empty commit,
# taken back after (`git reset --soft`). Where the bar runs (the VM); the files and the branch are put back.
#     tests/autorestart_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
pid() { qs list --all 2>/dev/null | awk -v want="$SHELL_DIR/shell.qml" '/Process ID/ { p = $3 } /Config path/ { if ($3 == want) print p }'; }
restart OSTROBAR_LOG_RESTARTS=1 >/dev/null 2>&1   # (the restart log on: config "logRestarts")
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
# the log says why (elements/scripts/barlog.sh), and the new bar logs too: it kept OSTROBAR_LOG_RESTARTS
rlog="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/restarts.log"
grep -q "	restart	$before	.*	files changed" "$rlog" 2>/dev/null || { echo "FAIL restarts.log has no \"files changed\" restart of $before"; bad=1; }
grep -q "	start	$after	" "$rlog" 2>/dev/null || { echo "FAIL restarts.log has no start of $after"; bad=1; }
# a new commit, no file changed: elements/Reloads.qml reads the checkout's commit every 5 s
if git -C "$SHELL_DIR" rev-parse --git-dir >/dev/null 2>&1; then
    restart OSTROBAR_WATCH_COMMITS=1 OSTROBAR_LOG_RESTARTS=1 >/dev/null 2>&1     # (a developer's setting, config "watchCommits")
    sleep 6; before=$(pid)
    git -C "$SHELL_DIR" -c user.name="ostrobar test" -c user.email=test@localhost commit -q --allow-empty -m "autorestart_test"
    after=""; for _ in $(seq 1 30); do after=$(pid); [ -n "$after" ] && [ "$after" != "$before" ] && break; sleep 0.5; done
    git -C "$SHELL_DIR" reset -q --soft HEAD~1
    if [ -z "$after" ] || [ "$after" = "$before" ]; then echo "FAIL a new commit didn't restart the bar"; bad=1; fi
    grep -q "	restart	$before	.*	new commit " "$rlog" 2>/dev/null || { echo "FAIL restarts.log has no \"new commit\" restart of $before"; bad=1; }
    sleep 9                                # (the branch put back: one more restart)
    out=""; for _ in $(seq 1 30); do out=$(ipc bar pills 2>&1 | grep '^\['); [ -n "$out" ] && break; sleep 0.5; done
    [ -n "$out" ] || { echo "FAIL the bar doesn't answer ipc after the commit's restart"; bad=1; }
    restart >/dev/null 2>&1
else
    echo "skip the commit check: the bar's folder isn't a git checkout"
fi
[ "$bad" = 0 ] && echo "the bar restarts on a change and on a new commit"
exit "$bad"
