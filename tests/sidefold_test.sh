#!/usr/bin/env bash
# On a side bar a hovered pill folds out sideways over the screen, its text included (CardPill /
# ButtonPill `folded`), its place on the bar as it was; resting on the tab doesn't open its peek, moving
# onto the folded-out part does; the keyboard landing on it folds it out and → (into the screen) opens
# its peek; a button pill with text (the window title) folds out too. The bar moved to the left for
# it, config.json put back after; screenshots in /tmp/shots. Where the bar runs (the VM), with the
# calendar on the bar (else: skipped).
#     tests/sidefold_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
win=""
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
put_back() { nav_off; rest; [ -n "$win" ] && kill "$win" 2>/dev/null; [ -f "$keep" ] && { cat "$keep" > "$C"; rm -f "$keep"; }; }
grep -q '"calendar"' <<<"$(ipc bar pills 2>/dev/null)" || { rm -f "$keep"; echo "skip: no calendar on the bar"; exit 0; }
trap put_back EXIT
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
set_cfg() {
    python3 - "$C" "$1" <<'PY'
import json, re, sys
p = sys.argv[1]; d = json.loads(re.sub(r"^\s*//.*$", "", open(p).read(), flags=re.M))
exec(sys.argv[2])
open(p, "w").write(json.dumps(d, indent=4, ensure_ascii=False) + "\n")
PY
    sleep 3
}
# field <type> <key>: the first such pill's value, lower case ("none": not on the bar)
field() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == sys.argv[1]]
v = s[0].get(sys.argv[2]) if s else "none"
print("yes" if v not in (None, False, "none") and sys.argv[2] == "open" else str(v).lower())' "$1" "$2"; }
# (waits for a field to become a value, a few seconds at most)
becomes() { for _ in $(seq 1 12); do [ "$(field "$1" "$2")" = "$3" ] && return 0; sleep 0.25; done; return 1; }

lines=$(log_lines)
set_cfg 'd["barEdge"] = "left"; d["barWidth"] = "compact"'
read -r sx sy sw sh < <(screen_geom "$(main_screen)")
mkdir -p /tmp/shots
rest; sleep 1.5      # (the rows settle: boxes come and go as the bar is rebuilt on its side)
read -r cx cy < <(steady_pill calendar) || { echo "FAIL no calendar on the side bar"; exit 1; }
long=$(field calendar height)
warp $(( sx + 2 )) "$cy"; sleep 0.2; glide "$cx" "$cy"; sleep 0.8
check "the calendar hovered: folded out" "[ \"\$(field calendar folded)\" = true ]"
check "…its place on the bar as it was ($long)" "[ \"\$(field calendar height)\" = $long ]"
check "…and resting on the tab doesn't open its peek" "[ \"\$(field calendar open)\" = none ]"
grim -g "$sx,$sy 400x$(( cy - sy + 120 ))" /tmp/shots/sidefold-hover.png
# (onto the folded-out part: just past the bar's edge, across the screen)
glide $(( cx + $(field calendar width) / 2 + 10 )) "$cy"
check "moving onto the folded-out part opens its peek" "becomes calendar open yes"
sleep 0.6
grim -g "$sx,$sy 700x$(( cy - sy + 400 ))" /tmp/shots/sidefold-peek.png
check "…and it's folded in again under the card" "[ \"\$(field calendar folded)\" = false ]"
rest
check "the pointer away: the peek closes" "becomes calendar open none"

# the keyboard: landing folds it out, → opens the peek
nav_off; ipc bar navTo calendar >/dev/null; sleep 0.5
check "the keyboard on it: folded out, no peek yet" "becomes calendar folded true && [ \"\$(field calendar open)\" = none ]"
ipc bar navKey right >/dev/null
check "→ (into the screen) opens its peek" "becomes calendar open yes"
nav_off
check "the navigation over: closed, folded in" "becomes calendar open none && becomes calendar folded false"

# the right side bar (mirrored): the fold out to the left, onto it opens the peek
set_cfg 'd["barEdge"] = "right"'
rest; sleep 1.5
read -r cx cy < <(steady_pill calendar) || { echo "FAIL no calendar on the right side bar"; exit 1; }
warp $(( sx + sw - 2 )) "$cy"; sleep 0.2; glide "$cx" "$cy"; sleep 0.8
check "right bar: the calendar hovered folds out" "[ \"\$(field calendar folded)\" = true ]"
grim -g "$(( sx + sw - 400 )),$sy 400x$(( cy - sy + 120 ))" /tmp/shots/sidefold-right.png
glide $(( cx - $(field calendar width) / 2 - 10 )) "$cy"
check "right bar: moving onto the fold (to the left) opens its peek" "becomes calendar open yes"
rest
check "right bar: the pointer away, it closes" "becomes calendar open none"
set_cfg 'd["barEdge"] = "left"'

# a button pill with text: the window title (a short bar of its own: the VM's screen moves it to ⋯)
kitty --title "Side bar fold test" sleep 120 >/dev/null 2>&1 & win=$!
sleep 1.5
set_cfg 'd["bar"] = {"left": ["windowTitle", "power"]}'
if read -r tx ty < <(steady_pill windowTitle 2>/dev/null); then
    rest; sleep 0.3; warp $(( sx + 2 )) "$ty"; sleep 0.2; glide "$tx" "$ty"; sleep 0.6
    check "the window title hovered: folded out, its title readable" "[ \"\$(field windowTitle folded)\" = true ]"
    grim -g "$sx,$sy 400x160" /tmp/shots/sidefold-title.png
    rest
    check "…folded in again when the pointer leaves" "becomes windowTitle folded false"
else
    echo "FAIL the window title isn't on the short bar"; bad=1
fi
new() { warnings_since "$lines" | grep -v "without the morph"; }
check "no new warnings" "[ -z \"\$(new)\" ]"
new | head -5
exit $bad
