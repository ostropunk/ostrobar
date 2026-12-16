# bash tests/vm/keys.sh: the bar driven by the keyboard alone, and what a screen reader is told of it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; noscreen BIG; kill $UNDER $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,grid} "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial
three='{ "a": [{ "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }] }'
bar="\"left\": [\"example\", $three], \"right\": [\"grid\", \"clock\", \"simple\"]"
with() { config <<<"{ \"bar\": { $bar }, \"keyboardStart\": \"left\" ${1:+, $1} }"; sleep 1.6; : >"$HEARD"; }
key() { for k in "$@"; do case $k in *+*) ydotool key ${k%+*}:1 ${k#*+}:1 ${k#*+}:0 ${k%+*}:0;; *) ydotool key $k:1 $k:0;; esac; sleep 0.12; done; sleep 0.35; }
nav() { timeout 3 "$BIN" bar nav; sleep 0.5; }
on() { tail -1 "$T/focus"; }
is() { ok "$1" "$(on)" "$2"; }
told() { grep -v prepare "$HEARD" | sed -E 's/^recorded ([23]) \S+ /\1 /; s/^recorded \S+ /1 /; s/^simple /s /; s/[{}"'"'"']//g; s/(msg|part|event): //g; s/  +/ /g' | paste -sd';'; : >"$HEARD"; }
ESC=1 TAB=15 SHIFT=42 ENTER=28 SPACE=57 LEFT=105 RIGHT=106 UP=103 DOWN=108 F6=64
kitty --class under sh -c "cat >$T/under" >/dev/null 2>&1 & UNDER=$!
: >"$HEARD"; config <<<"{ \"bar\": { $bar }, \"keyboardStart\": \"left\" }"; timeout 3 "$BIN" bar nav; ok "a command with no bar says so" $? 1; "$BIN" bar fly 2>/dev/null; ok "whatever it is" $? 1
begin; point 600 600; sleep 1; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5

echo "== on the bar"
nav; is "it starts at the left" "button: Example"; shot Virtual-1 ring
key $RIGHT; is "→" "button: List: 3 min"; ok "its card opens for a look" "$(told)" "1 opened, peek"; shot Virtual-1 peek
key $RIGHT $RIGHT $RIGHT; is "→ over to the other end" "button: Grid"; key $RIGHT; is "past one that can't be used" "button: Simple"
key $RIGHT; is "and round" "button: Example"; key $LEFT; is "← round the other way" "button: Simple"
key $TAB $SHIFT+$TAB $SHIFT+$TAB; is "Tab and Shift+Tab too" "button: Grid"
told >/dev/null; key $ESC; sleep 0.3; wtype 'back'; wtype -k Return; sleep 0.3; ok "Esc gives the keyboard back" "$(tail -1 "$T/under")" back
nav; is "it starts at the left again" "button: Example"; nav; wtype 'again'; wtype -k Return; sleep 0.3; ok "the command gives it back too" "$(tail -1 "$T/under")" again
nav; key $ENTER; sleep 0.3; wtype 'clicked'; wtype -k Return; sleep 0.4; ok "Enter on one without a card clicks it, and lets go" "$(tail -1 "$T/under")" clicked

echo "== in a card"
nav; key $RIGHT $DOWN; is "↓ goes in, where the pill says" "button: Line 1, 3 min"; key $DOWN $DOWN; is "↓ ↓" "button: Line 3, 9 min"; shot Virtual-1 row
key $UP $UP $UP; is "↑ up to the buttons" "toggle button: All"; key $RIGHT; is "→" "toggle button: Late"; told >/dev/null; key $SPACE; ok "a chip says that it's on" "$(told)" "1 action, action: late, value: true"; key $SPACE; key $RIGHT; is "→" "button: Refresh"; told >/dev/null; key $SPACE; ok "Space uses it" "$(told)" "1 action, action: refresh"
key $UP $UP; is "↑ out to the bar" "button: List: 3 min"; ok "closes it" "$(told)" "1 closed"
key $DOWN; for i in $(seq 30); do ydotool key $DOWN:1 $DOWN:0; sleep 0.03; done; sleep 0.4; is "a long list is scrolled" "button: Line 30, 90 min"; shot Virtual-1 scrolled
key $ESC; is "Esc: back on its tab" "button: List: 3 min"
key $RIGHT $ENTER; key $TAB; echo "     in the drawing: $(on)"; key $TAB $TAB; echo "     and on: $(on)"; key $ESC; told >/dev/null
key $RIGHT $ENTER; is "a text field" "text: Name"; wtype 'a b'; sleep 0.3; ok "Space and letters are typed" "$(told | grep -o 'value: a b')" "value: a b"
key $DOWN; is "↓ to the next" "password text: Password"; wtype 'hunter2'; key $DOWN $DOWN $DOWN $DOWN; is "and on to the slider" "slider: Size"; told >/dev/null; key $RIGHT $RIGHT; ok "→ moves it" "$(told | grep -o '[^ ]*$')" 42.0
ok "no password was said" "$(grep -c hunter2 "$T/focus")" 0; key $ESC $ESC

echo "== a month: one stop, with the arrows in it"
nav; key $LEFT $LEFT $ENTER; told >/dev/null; is "at the top" "button: Before"; key $DOWN; is "↓ into it, where it stands" "button: day 10"
key $RIGHT; is "→ a day" "button: day 11"; key $DOWN; is "↓ a week" "button: day 18"; key $SPACE; sleep 0.3; is "chosen, and still there" "button: day 18"; ok "the pill knows" "$(told)" "action day:18"; shot Virtual-1 month
key $TAB; is "Tab goes past the rest of it" "button: Event 1, 12:00"; key $SHIFT+$TAB; is "and back to the day it stands on" "button: day 18"
key $DOWN $DOWN; is "↓ out of it, to the text under it" "label: A note in a frame, long enough to go on over several lines of the card so it's seen that it does."
ydotool key 20:1 20:0; ydotool key 42:1 50:1 50:0 42:0; ydotool key 45:1 45:0; sleep 0.4; ok "its own keys" "$(told)" "key grid.today;key grid.more"; key $ESC $ESC

echo "== a card the mouse opened"
click 130 17; sleep 0.4; key $DOWN; is "the arrows go on in it" "button: Line 2, 6 min"; key $UP $UP $UP; key $UP; is "and out onto the bar" "button: List: 3 min"; key $ESC; point 600 600; sleep 0.5
click 130 17; sleep 0.4; nav; key $ESC; is "the command goes into the one that's open" "button: List: 3 min"; key $ESC; told >/dev/null

echo "== the settings, and your keys"
point 600 600
with '"keyboardPeek": false, "keyboardVim": true'; nav; key 38; is "vim's l" "button: List: 3 min"; ok "no card by itself" "$(told)" ""; shot Virtual-1 no-peek; key 36 36; is "and j" "button: Line 2, 6 min"; key $ESC $ESC
echo '{ "bar": { "bar.right": ["n"],
"bar.left": ["Left"], "bar.use": ["Space"], "bar.back": ["q"], "bar.next": ["n"] } }' >"$T/config/ostrobar/keys.json"; sleep 1.5
nav; key 49; is "keys of your own, followed as they change" "button: List: 3 min"; key 16; sleep 0.2; wtype 'mine'; wtype -k Return; sleep 0.3; ok "to leave with too" "$(tail -1 "$T/under")" mine
ok "what's wrong in them is said" "$(grep -c 'is both bar.right and bar.next' "$LOG")" 1; rm "$T/config/ostrobar/keys.json"; with '"keyboardStart": "grid"'

echo "== more bars"
config <<<"{ \"keyboardStart\": \"left\", \"keyboardPeek\": false, \"bar\": { \"top\": { \"left\": [\"example\"] }, \"bottom\": { \"left\": [\"simple\"] }, \"side\": { \"left\": { \"top\": [\"grid\", $three] } } } }"; sleep 1.8
nav; is "the top one first" "button: Example: Example 1"; key $F6; is "F6: the left one" "button: Grid"; key $DOWN; is "↓ goes along it" "button: List: 3 min"; key $RIGHT; is "→ into the screen" "button: Line 1, 3 min"; key $LEFT; is "← and back" "button: List: 3 min"
key $F6; is "F6: the bottom one" "button: Simple"; key $UP; echo "     ↑ into it: $(on)"; key $ESC $F6; is "and round" "button: Example: Example 1"; key $SHIFT+$F6; is "Shift+F6" "button: Simple"; key $ESC
screen BIG 2560x1440@60 1280x0; config <<<'{ "keyboardStart": "left", "bar": { "left": ["example"] }, "monitors": { "BIG": { "left": ["simple"] } } }'; sleep 1.8; point 2000 900; sleep 0.3; nav; is "the bar on the screen you're on" "button: Simple"; key $ESC

ok "every stop has a name" "$(grep -c 'no name' "$T/focus")" 0
grep -E "WARNING|CRITICAL|panick|^error" "$LOG" | sort | uniq -c
echo "$BAD failed"
