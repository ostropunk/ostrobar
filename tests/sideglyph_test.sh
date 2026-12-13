#!/usr/bin/env bash
# A side bar shows each pill's glyph alone unless it keeps its text ("sideText", elements/Glyph.qml):
# the bar moved to the left; the clock keeps its time in rows (longer than a glyph), the calendar
# shows the day on a calendar page (about as short as a glyph-only pill) until { "calendar": { "sideText": true } }
# brings its date back; the window title (text only, no glyph) shows its name's first letter
# (`bare`), ⏻ and a Python pill (if on the bar) their glyphs; no new warnings. Where the bar runs (the VM), with the clock, calendar and window title on
# the bar (else: skipped). config.json put back after; screenshots of the side bar in /tmp/shots.
#     tests/sideglyph_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
win=""
sig=""; capsed=0
put_back() { [ -n "$sig" ] && kill "$sig" 2>/dev/null; [ "$capsed" = 1 ] && python3 -I "$SHELL_DIR/pills/lockKey/scripts/lockkeys.py" toggle caps >/dev/null 2>&1; [ -n "$win" ] && kill "$win" 2>/dev/null; [ -f "$keep" ] && { cat "$keep" > "$C"; rm -f "$keep"; }; }
trap put_back EXIT
pills=$(ipc bar pills 2>/dev/null)
for t in clock calendar windowTitle; do
    grep -q "\"$t\"" <<<"$pills" || [ $t = windowTitle ] || { echo "skip: no $t on the bar"; exit 0; }
done
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
# set <python on d>: config.json changed, then wait for the bar to rebuild
set_cfg() {
    python3 - "$C" "$1" <<'PY'
import json, re, sys
p = sys.argv[1]; d = json.loads(re.sub(r"^\s*//.*$", "", open(p).read(), flags=re.M))
exec(sys.argv[2])
open(p, "w").write(json.dumps(d, indent=4, ensure_ascii=False) + "\n")
PY
    sleep 3
}
# along <type>: a pill's length along the bar (its height on a side bar), the first on the main screen
along() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == sys.argv[1]]
print(s[0]["height"] if s else -1)' "$1"; }
field() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == sys.argv[1]]
print(str(s[0].get(sys.argv[2])).lower() if s else "none")' "$1" "$2"; }
on_side() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == "clock"]
sys.exit(0 if s and s[0]["height"] > s[0]["width"] else 1)'; }

lines=$(log_lines)
# a window, so the window title shows (text only: its first letter on a side bar)
kitty --title "Side bar test" sleep 120 >/dev/null 2>&1 & win=$!
sleep 1.5
set_cfg 'd["barEdge"] = "left"; d["barWidth"] = "compact"'
for _ in $(seq 1 10); do on_side && break; sleep 0.5; done
check "the bar is on the left" "on_side"
power=$(along power); clock=$(along clock); cal=$(along calendar)
echo "     along the bar: power $power, clock $clock, calendar $cal"
check "the clock keeps its text (sideText)" "[ \"$(field clock sideText)\" = true ]"
check "…its time in rows: longer than a glyph alone" "[ $clock -gt $(( power + 10 )) ]"
check "the calendar: its day on a calendar page, about a glyph long ($cal)" "[ $cal -le $(( power + 16 )) ]"
if grep -q '"pythonExample"' <<<"$pills"; then
    py=$(along pythonExample)
    check "a Python pill (PythonPill): its glyph, its text left out ($py)" "[ \"$(field pythonExample bare)\" = false ] && [ $py -gt 0 ] && [ $py -le $(( power + 4 )) ]"
fi
mkdir -p /tmp/shots
read -r x y w h < <(screen_geom "$(main_screen)")
grim -g "$x,$y 80x$h" /tmp/shots/sideglyph-compact.png
set_cfg 'import copy
def walk(x):
    if isinstance(x, list):
        for i, e in enumerate(x):
            if e == "calendar": x[i] = {"calendar": {"sideText": True}}
            else: walk(e)
    elif isinstance(x, dict):
        for v in x.values(): walk(v)
walk(d.get("bar", {}))'
cal2=$(along calendar)
echo "     the calendar with its text: $cal2"
check "{ \"calendar\": { \"sideText\": true } }: its date back, in rows" "[ $cal2 -gt $(( cal + 20 )) ]"
set_cfg 'd["barWidth"] = "wide"'
grim -g "$x,$y 120x$h" /tmp/shots/sideglyph-wide.png
# a short bar of its own (the VM's screen moves the window title to ⋯ for lack of room)
set_cfg 'd["bar"] = {"left": ["windowTitle", {"lockKey": {"key": "caps"}}, "power"]}'
grim -g "$x,$y 120x400" /tmp/shots/sideglyph-letter.png
check "the window title (text only): its name's first letter (bare)" "[ \"$(field windowTitle bare)\" = true ]"
check "the lock key (its own keycap, no text): no letter over it" "[ \"\$(field lockKey bare)\" != true ]"
check "⏻ (a symbol, not the icon font's): its glyph, not a letter" "[ \"$(field power bare)\" = false ] && [ $(along power) -gt 0 ]"
# counts and marks: badges on the glyph (Badge). Signal's unread from a window titled as Signal's
# (no Signal, nothing sent), the caps lock switched on and back
set_cfg 'd["bar"] = {"left": [{"lockKey": {"key": "caps"}}, "signal", "power"]}'
kitty --class signal --title "Signal (3)" sleep 120 >/dev/null 2>&1 & sig=$!
python3 -I "$SHELL_DIR/pills/lockKey/scripts/lockkeys.py" toggle caps >/dev/null 2>&1 && capsed=1
sleep 2
check "Signal's 3 unread: a badge on its icon" "[ \"\$(field signal badges)\" = 1 ]"
if [ "$capsed" = 1 ]; then
    check "the caps lock on: its lock a badge on the keycap" "[ \"\$(field lockKey badges)\" = 1 ]"
else echo "  skip the lock key's badge (the bar can't switch caps lock here)"; fi
grim -g "$x,$y 120x300" /tmp/shots/sideglyph-badges.png
set_cfg 'd["barEdge"] = "top"'
sleep 1.5
check "a top bar: Signal's count as text, no badge" "[ \"\$(field signal badges)\" = 0 ]"
grim -g "$x,$y 400x60" /tmp/shots/sideglyph-badges-top.png
set_cfg 'd["barEdge"] = "left"'

# (music's morph on a side bar warns on main too: not this test's)
new() { warnings_since "$lines" | grep -v "without the morph"; }
check "no new warnings" "[ -z \"\$(new)\" ]"
new | head -5
exit $bad
