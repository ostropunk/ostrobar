# bash tests/vm/editor.sh: ⚙'s theme editor, with the keyboard and the pointer. (hyprpicker is a stand-in.)
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/bin"; export PATH=$T/bin:$PATH
cat >"$T/bin/hyprpicker" <<P
#!/bin/sh
"$BIN" bar pills >"$T/while"; grim -o Virtual-1 "$SHOTS/picking.png"; echo "#B16286"
P
chmod +x "$T/bin/hyprpicker"
config <<<'{ "theme": "nord/dark", "bar": { "right": ["settings"] } }'
begin; listen; TABS=90
OWN=$T/config/ostrobar/themes
# The colour of the box on the bar, which is "bg" in the theme
bg() { timeout 5 grim -g "1246,24 1x1" -t ppm - | tail -c3 | od -An -tx1 | tr -d ' \n'; }
# Like the one in probe.sh, but continues as soon as the keyboard has moved, because this page is long
to() { n=0; until [[ "$(on)" == $1 ]] || [ $((n += 1)) -gt $TABS ]; do
        was=$(wc -l <"$T/focus"); ydotool key $TAB:1 $TAB:0; m=0
        until [ "$(wc -l <"$T/focus")" != "$was" ] || [ $((m += 1)) -gt 25 ]; do sleep 0.02; done; sleep 0.08; done
    [[ "$(on)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(on)"; BAD=$((BAD + 1)); }; }
# made FILE KEY…: prints a value from FILE
made() { python3 - "$@" <<'P'
import json, re, sys
try: at = json.loads(re.sub(r"^\s*//.*$", "", open(sys.argv[1]).read(), flags=re.M))
except OSError: at = {}
for key in sys.argv[2:]: at = (at or {}).get(key)
print(at if isinstance(at, str) else json.dumps(at))
P
}
differs() { [ "$2" != "$3" ] && echo "ok   $1" || { echo "FAIL $1: still \"$2\""; BAD=$((BAD + 1)); }; }
section() { o settings section editor >/dev/null; sleep 1.2; }
type_in() { key $ENTER 29+30; ydotool type -d 30 "$1" >/dev/null; key $ENTER; sleep 0.5; }
KITTY=$T/state/ostrobar/theme/kitty.conf

echo "== a colour moved, and cancelled"
before=$(bg); section; shot Virtual-1 editor
ok "opening it changes nothing" "$(bg) $(says theme)" "$before \"nord/dark\""
to "slider: Hue*"; PAUSE=0.04 key $(for _ in $(seq 70); do echo $RIGHT; done); sleep 1
differs "the bar wears it at once" "$(bg)" "$before"; ok "the keyboard is still on it" "$(on | cut -c1-11)" "slider: Hue"
ok "nothing's written" "$(says theme) $(ls "$OWN" 2>/dev/null)" '"nord/dark" '; shot Virtual-1 moved
to "button: Cancel"; key $SPACE; sleep 1; ok "cancelled" "$(bg) $(says theme)" "$before \"nord/dark\""

echo "== kept without a name"
to "slider: Hue*"; PAUSE=0.04 key $(for _ in $(seq 70); do echo $RIGHT; done); sleep 0.8; during=$(bg)
o settings close; sleep 2; ok "closed: kept" "$(bg) $(says theme)" "$during \"current/dark\""
ok "with how it was made" "$(made "$OWN/current/dark.json" made harmony) $(made "$OWN/current/dark.json" name)" "complementary Current"
ok "the same colour" "$(made "$OWN/current/dark.json" colors bg)" "#$during"

echo "== a colour by hand"
section; to "button: Error"; key $SPACE; to "text: Error"; type_in "#ff00ff"; to "button: Error: Choose automatically"
shot Virtual-1 by_hand; to "button: Error: Colour picker"; key $SPACE; sleep 0.5; shot Virtual-1 picker
to "*: Error: Colour picker: *"; here=$(on); echo "     $here"; announced >/dev/null
key $LEFT $LEFT $LEFT; said=$(announced); echo "     $said"; differs "the arrows move it, and it's said" "$said" ""
key $TAB; echo "     $(on)"; ok "then the hues" "$(on | grep -c 'Error: Hue: ')" 1; key $DOWN $DOWN
to "button: Error: Set"; ok "not kept yet" "$(made "$OWN/current/dark.json" made pins)" null; key $SPACE; sleep 0.8
ok "set: the keyboard is back on its square" "$(on)" "button: Error: Colour picker"
to "button: Done"; key $SPACE; sleep 1.5; pin=$(made "$OWN/current/dark.json" made pins error)
differs "kept, as it was moved" "$pin" "#ff00ff"; ok "it's the theme's" "$(made "$OWN/current/dark.json" colors error)" "$pin"
to "button: Error, chosen by you"; key $SPACE; to "button: Error: Choose automatically"; key $SPACE; sleep 0.6
to "button: Done"; key $SPACE; sleep 1.5; ok "worked out again" "$(made "$OWN/current/dark.json" made pins)" null

echo "== with the pointer"
to "button: Error"; key $SPACE; to "button: Error: Colour picker"; key $SPACE; sleep 0.8; to "*: Error: Colour picker: *"; shot Virtual-1 drag_before
# Find the colour square by its colours: a row that goes from white to a hue
square() { grim -o Virtual-1 -t ppm - | python3 -c '
import sys
kind, size, most, p = sys.stdin.buffer.read().split(b"\n", 3); w, h = map(int, size.split())
at = lambda x, y: p[(y * w + x) * 3:(y * w + x) * 3 + 3]
def ramp(x, y):  # from white to a hue, without a jump
    a, b = at(x, y), at(x + 160, y)
    return min(a) > 240 and max(b) - min(b) > 180 and all(abs(at(x + i, y)[c] - at(x + i + 4, y)[c]) < 14 for i in range(0, 160, 4) for c in range(3))
print(*next(((x, y) for y in range(60, h - 180) for x in range(466, w - 170, 2) if ramp(x, y)), (0, 0)))
'; }
# Wait until the page has stopped moving.
n=0; until [ "$(square)" = "${at:=$(square)}" ] && [ "$at" != "0 0" ] || [ $((n += 1)) -gt 10 ]; do at=; sleep 0.2; done
read -r X Y < <(square); echo "     the square is at $X $Y"
if [ "$X" != 0 ]; then
    was=$(on); point $((X + 30)) $((Y + 30)); ydotool click 0x40 >/dev/null; sleep 0.3
    for _ in $(seq 12); do ydotool mousemove -x 8 -y 6 >/dev/null; sleep 0.05; done; shot Virtual-1 dragging; Y2=$(square | cut -d' ' -f2); ok "the page stays where it is" "$Y2" "$Y"
    ydotool click 0x80 >/dev/null; sleep 1; shot Virtual-1 dragged; ok "let go, too" "$(square | cut -d' ' -f2)" "$Y"
    ok "the card is open" "$(open)" '"open":"full"'; to "button: Error: Set"; key $SPACE; to "button: Done"; key $SPACE; sleep 1.5
    differs "dragged there" "$(made "$OWN/current/dark.json" made pins)" null
else echo "FAIL the square isn't found"; BAD=$((BAD + 1)); fi

echo "== from the screen"
to "button: Colour: Pick a colour from the screen"; key $SPACE; sleep 3
ok "the card was out of the way" "$(grep -c '"open":"full"' "$T/while")" 0; ok "and is back" "$(open)" '"open":"full"'
ok "the keyboard too" "$(on)" "button: Colour: Pick a colour from the screen"; shot Virtual-1 picked
to "button: Done"; key $SPACE; sleep 1.5; ok "it's made from that" "$(made "$OWN/current/dark.json" made base)" "#b16286"

echo "== by a name"
to "*: Variant: *"; key $SPACE; sleep 0.5; key $DOWN $ENTER; sleep 1; shot Virtual-1 light
to "*: Matching colours"; key $SPACE; sleep 0.5
to "text: Name"; key $ENTER; ydotool type -d 30 "Nord" >/dev/null; sleep 0.5; key $TAB; ok "now it can be saved" "$(on)" "button: Save as a new theme"
key $SPACE; sleep 1; shot Virtual-1 refused; ok "not one of the bar's" "$(says theme) $(ls "$OWN" | paste -sd' ')" '"current/dark" current'
to "text: Name"; key $ENTER 29+30; ydotool type -d 30 "Night sea" >/dev/null; key $TAB; key $SPACE; sleep 2; shot Virtual-1 saved
ok "saved, and on" "$(says theme) $(o theme get)" '"night-sea/light" night-sea/light'
F=$OWN/night-sea/light.json; ok "as it was made" "$(made "$F" name) $(made "$F" made base) $(made "$F" made set)" "Night sea #b16286 true"
sleep 2; ok "the apps have it" "$(grep -ic "$(made "$F" colors bg)" "$KITTY" | sed 's/[1-9][0-9]*/yes/')" yes
o settings close; sleep 1; ok "nothing more is kept" "$(says theme)" '"night-sea/light"'

ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't|isn't kept" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
