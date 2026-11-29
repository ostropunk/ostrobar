#!/bin/bash
# still_test.sh: nothing in the bar moves while a card is open. Hovers every pill with a hover card on
# the main screen (real motion, `hover`) and checks that every other pill stays where it was (± 1 px):
# a card is drawn over its neighbours, it doesn't push them aside, and it opens under its own pill. Exit 1 on a failure. Run where the
# bar runs (the test VM); hands off the mouse while it runs.
. "$(dirname "$0")/lib.sh"
SCR=$(main_screen)
snap() { ipc bar pills | python3 -I -c '
import json, sys
print(json.dumps([p for p in json.load(sys.stdin) if p["screen"] == sys.argv[1]]))' "$SCR"; }
rest; sleep 1
BEFORE=$(snap)
mapfile -t PILLS < <(python3 -I -c '
import json, sys
seen = set()
for p in json.loads(sys.argv[1]):
    if p.get("peek") and p["type"] not in seen: seen.add(p["type"]); print(p["type"])' "$BEFORE")
fail=0
for t in "${PILLS[@]}"; do
    hover "$t" "$SCR" >/dev/null || continue
    sleep 1
    python3 -I -c '
import json, sys
t, a, b = sys.argv[1], json.loads(sys.argv[2]), json.loads(sys.argv[3])
key = lambda p: (p["type"], p["y"] // 100)
was = {}
for p in a: was.setdefault(key(p), []).append(p)
moved = []
for p in b:
    if p["type"] == t or not was.get(key(p)): continue
    q = was[key(p)].pop(0)
    if abs(p["x"] - q["x"]) > 1: moved.append("%s %d→%d" % (p["type"], q["x"], p["x"]))
me = [p for p in b if p["type"] == t and p.get("open")]
if me:   # its card under it: over the middle of the pill (at the edge of the screen the card keeps its margin)
    p, c = me[0], me[0]["open"]
    if not c["x"] <= p["x"] + p["width"] // 2 <= c["x"] + c["width"]:
        moved.append("its card at %d–%d, not under it (%d–%d)" % (c["x"], c["x"] + c["width"], p["x"], p["x"] + p["width"]))
if moved: print("FAIL %s open: moved %s" % (t, ", ".join(moved))); sys.exit(1)
print("ok   " + t)' "$t" "$BEFORE" "$(snap)" || fail=1
    rest; sleep 0.8
done
[ ${#PILLS[@]} -gt 0 ] || { echo "no pills with a hover card found"; exit 1; }
exit $fail
