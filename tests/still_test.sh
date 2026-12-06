#!/bin/bash
# still_test.sh: nothing in the bar moves while a card is open. Hovers every pill with a hover card on
# the main screen (real motion, `hover`) and checks, while the card opens and once it's open, that
# every pill (its own tabs too) stays where it was (± 1 px):
# a card is drawn over its neighbours, it doesn't push them aside, and it opens under its own pill. Exit 1 on a failure. Run where the
# bar runs (the test VM); hands off the mouse while it runs.
. "$(dirname "$0")/lib.sh"
SCR=$(main_screen)
snap() { ipc bar pills | python3 -I -c '
import json, sys
print(json.dumps([p for p in json.load(sys.stdin) if p["screen"] == sys.argv[1]]))' "$SCR"; }
# until the bar stands still: two snapshots alike, 0.2 s apart (at most ~4 s). A closed card can leave
# the rows settling for a moment (a crowded bar's give-way steps: a box to the second row and back, a
# pill shrinking), and a "before" taken then saw a move that wasn't the card's
settle() { local a b; a=$(snap); for _ in $(seq 1 20); do sleep 0.2; b=$(snap); [ "$a" = "$b" ] && break; a=$b; done; }
rest; sleep 1; settle
BEFORE=$(snap)
mapfile -t PILLS < <(python3 -I -c '
import json, sys
seen = set()
for p in json.loads(sys.argv[1]):
    if p.get("peek") and p["type"] not in seen: seen.add(p["type"]); print(p["type"])' "$BEFORE")
fail=0
for t in "${PILLS[@]}"; do
    BEFORE=$(snap)   # (just before: a pill's own text, a clock or a count, may have changed since)
    hover "$t" "$SCR" >/dev/null || continue
    # while the card opens (its animation) and once it's open: every snapshot, one JSON line each
    SNAPS=$(for _ in 1 2 3 4 5 6 7 8 9 10; do snap; sleep 0.05; done; sleep 0.6; snap)
    python3 -I -c '
import json, sys
t, a, snaps = sys.argv[1], json.loads(sys.argv[2]), [json.loads(l) for l in sys.argv[3].splitlines() if l.strip()]
key = lambda p: (p["type"], p["y"] // 100)
moved = []
widths = lambda s: sorted((key(p), p["width"]) for p in s)
for b in snaps:   # every pill, its own included (its tabs stay where they are while its card opens)
    if widths(b) != widths(a): continue   # a pill changed its own width (a count, a clock): the row moved for that
    was = {}
    for p in a: was.setdefault(key(p), []).append(p)
    for p in b:
        if not was.get(key(p)): continue
        q = was[key(p)].pop(0)
        m = "%s %d→%d" % (p["type"], q["x"], p["x"])
        if abs(p["x"] - q["x"]) > 1 and m not in moved:
            moved.append(m)
            if len(moved) == 1:   # what the row looked like then (a move with no pill wider: something between them)
                sys.stderr.write("      before: %s\n      then:   %s\n" % (
                    " ".join("%s@%d+%d" % (x["type"], x["x"], x["width"]) for x in sorted(a, key=lambda x: x["x"])),
                    " ".join("%s@%d+%d" % (x["type"], x["x"], x["width"]) for x in sorted(b, key=lambda x: x["x"]))))
me = [p for p in snaps[-1] if p["type"] == t and p.get("open")]
if me:   # its card under it: over the middle of the pill (at the edge of the screen the card keeps its margin)
    p, c = me[0], me[0]["open"]
    if not c["x"] <= p["x"] + p["width"] // 2 <= c["x"] + c["width"]:
        moved.append("its card at %d–%d, not under it (%d–%d)" % (c["x"], c["x"] + c["width"], p["x"], p["x"] + p["width"]))
if moved: print("FAIL %s open: moved %s" % (t, ", ".join(moved))); sys.exit(1)
print("ok   " + t)' "$t" "$BEFORE" "$SNAPS" || fail=1
    rest; sleep 0.8; settle
done
[ ${#PILLS[@]} -gt 0 ] || { echo "no pills with a hover card found"; exit 1; }
exit $fail
