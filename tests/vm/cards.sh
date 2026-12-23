# bash tests/vm/cards.sh: cards and panels: opening, pinning, closing, what's in them used, on every edge and screen.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; noscreen BIG; kill $UNDER 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,badPill} "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial
three='{ "a": [{ "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }] }'
bar="\"left\": [\"example\", $three], \"right\": [\"simple\"]"
LIST=130; DRAWING=220; FIELDS=300; AWAY="900 700"
with() { config <<<"{ \"bar\": { $bar }, \"reduceMotion\": ${1:-false} ${2:+, $2} }"; sleep ${3:-1.6}; new; }
new() { : >"$HEARD"; }
told() { sed -E 's/^(recorded[ 0-9]*|simple) ([A-Za-z]+-?[0-9]* )?/\1 /' "$HEARD" | grep -v prepare | sed -E 's/recorded /1 /; s/^(1 )?([23]) /\2 /; s/[{}"'"'"']//g; s/(msg|part): //g; s/, rows: [0-9]+//g; s/  +/ /g' | paste -sd';'; }
heard() { ok "$1" "$(told)" "$2"; new; }
ESC=1; TAB=15; ENTER=28; SPACE=57; RIGHT=106; DOWN=108
same() { [ "$(magick "$SHOTS/$1.png" -crop "$3" +repage rgb:- | md5sum)" = "$(magick "$SHOTS/$2.png" -crop "$3" +repage rgb:- | md5sum)" ] && echo same || echo other; }

kitty --class under sh -c "cat >$T/under" >/dev/null 2>&1 & UNDER=$!
: >"$HEARD"; config <<<"{ \"bar\": { $bar } }"; begin; point $AWAY; sleep 1.5; new; shot Virtual-1 closed

echo "== hovering"
hyprctl dispatch "hl.dsp.cursor.move({x = $LIST, y = 17})" >/dev/null; ydotool mousemove -x 1 -y 0; ydotool mousemove -x 0 -y 500; point $AWAY; sleep 0.8; heard "passing by opens nothing" ""
point $LIST 17; sleep 0.6; shot Virtual-1 peek; heard "resting opens" "1 opened, peek"
point $LIST 110; sleep 0.8; heard "it stays with the pointer on it" ""
point $AWAY; sleep 0.15; point $LIST 110; sleep 0.8; heard "and through a slip outside" ""
point $DRAWING 17; sleep 0.5; heard "another tab takes over" "1 closed;2 opened, peek"
point $AWAY; sleep 1; heard "leaving closes" "2 closed"; shot Virtual-1 left; ok "and all is as before" "$(same closed left 1280x34+0+0)" same

echo "== pinning"
click $LIST 17; sleep 0.5; heard "a click pins" "1 opened, peek;1 opened, full" ; point $AWAY; sleep 0.8; heard "leaving it doesn't close it" ""
point $DRAWING 17; sleep 0.6; heard "nor does hovering another" ""; shot Virtual-1 pinned
click $DRAWING 17; sleep 0.5; heard "a click on another goes to that" "1 closed;2 opened, full"
click $DRAWING 17; sleep 0.8; heard "one on its own tab closes it" "2 closed, byTab: true"
click $DRAWING 17; sleep 0.8; heard "and one more opens it: no hover first" "2 opened, full"
click $DRAWING 350; sleep 0.8; heard "its empty space is as its tab" "2 closed, byTab: true"
point $AWAY; click $LIST 17; sleep 0.5; new; key $ESC; heard "Esc closes" "1 closed"
point $AWAY; sleep 0.3; click $LIST 17; sleep 0.5; new; click 900 300; sleep 0.8; heard "a click elsewhere closes" "1 closed"
wtype 'under'; wtype -k Return; sleep 0.4; ok "and the window there has the keyboard" "$(tail -1 "$T/under")" under
point $LIST 17; sleep 0.6; point $((LIST + 600)) 100; sleep 0.1; new; click $((LIST + 600)) 100; wtype 'beside'; wtype -k Return; sleep 0.4; ok "beside a card it clicks through" "$(tail -1 "$T/under")" beside; point $AWAY; sleep 0.8; new

echo "== what's in it, used"
click $FIELDS 17; sleep 0.6; shot Virtual-1 fresh; new; wtype 'Anna'; wtype -k Return; sleep 0.3; heard "the first field has the keyboard" "3 action, action: userTyped, value: A;3 action, action: userTyped, value: An;3 action, action: userTyped, value: Ann;3 action, action: userTyped, value: Anna;3 action, action: user, value: Anna"
key $TAB; wtype 'hunter2'; wtype -k Return; sleep 0.3; heard "a secret" "3 action, action: password, value: (a secret, 7 long)"; shot Virtual-1 typed
ok "is in no log" "$(grep -c hunter2 "$LOG")" 0
ok "and gone from the field" "$(same fresh typed 380x12+180+146)" same
key $TAB; wtype -M ctrl a -m ctrl; wtype '6.15'; wtype -k Return; sleep 0.3; heard "a time" "3 action, action: at, value: 375.0"
key $TAB $SPACE $DOWN $ENTER; sleep 0.4; heard "a drop-down, with the keyboard" "3 action, action: server, value: b"
key $TAB $SPACE; heard "a switch" "3 action, action: keep, value: false"
PAUSE=0.08 key $TAB $RIGHT $RIGHT $RIGHT; sleep 0.4; heard "a slider tells where it stops, once" "3 action, action: size, value: 43.0"
key $TAB $SPACE; heard "a button" "3 action, action: signIn"; shot Virtual-1 used
key $TAB $TAB; wtype "B"; sleep 0.3; heard "and Tab goes round in the card, past its heading" "3 action, action: userTyped, value: B"; wtype -M ctrl a -m ctrl; wtype "Anna"; for _ in 1 2; do ydotool key 42:1 15:1 15:0 42:0; sleep 0.2; done
ydotool key 42:1 15:1 15:0 42:0; sleep 0.3; click $FIELDS 17 0xC2; sleep 0.6; shot Virtual-1 changed; new; key $RIGHT; sleep 0.4; heard "the pill moves the slider, and the keyboard is still on it" "3 action, action: size, value: 61.0"
ok "what was typed is still there" "$(same used changed 300x22+120+64)" same
o recorded turn "recorded 3" >/dev/null; sleep 0.5; key $RIGHT; sleep 0.4; heard "the parts change places, and the keyboard goes along" "3 action, action: size, value: 61.0"
key $ESC; point $AWAY; sleep 0.8; new
click $LIST 17; sleep 0.6; click $LIST 17 0xC2; sleep 0.8; shot Virtual-1 shorter; ok "a row that changed" "$(same pinned shorter 100x20+600+84)" other; key $ESC; point $AWAY; sleep 0.8; new

echo "== the simple form"
click 1230 17; sleep 0.6; heard "it's told once that it opened" "simple event: open"; shot Virtual-1 simple
key $TAB $SPACE; sleep 0.2; new; key $ESC; point $AWAY; sleep 0.5; new
point 1230 17; sleep 0.6; click 1140 73; sleep 0.4; heard "a slider used on a hovered card" "simple event: open;simple event: action, action: much, value: 20"; point $AWAY; sleep 0.8; shot Virtual-1 simple-pinned; ok "pins it" "$(same simple-pinned closed 200x60+1060+50)" other; key $ESC; new

echo "== settings"
with false '"hoverPeek": false'; point $LIST 17; sleep 0.6; heard "no hovering" ""; click $LIST 17; sleep 0.4; heard "but a click" "1 opened, full"; key $ESC
point $AWAY; with false '"cardTimes": { "opens": 1500, "closes": 50 }'; point $LIST 17; sleep 0.8; heard "your own times: not yet" ""; sleep 1.2; heard "now" "1 opened, peek"; point $AWAY; sleep 0.5; shot Virtual-1 timed
with true; point $AWAY; click $DRAWING 17; sleep 0.12; shot Virtual-1 still; sleep 0.5; shot Virtual-1 stiller; ok "with no motion it's there at once" "$(same still stiller 700x400+0+60)" same; key $ESC; point $AWAY; sleep 0.6

echo "== the bar's own"
config <<<'{ "language": "sv", "bar": { "left": ["nopill", { "badPill": { "do": "crash" } }] } }'; sleep 18; shot Virtual-1 own-closed
click 25 17; sleep 0.6; shot Virtual-1 stopped; n=$(grep -c 'badPill: started' "$LOG"); key $SPACE; sleep 1; ok "a stopped pill's button starts it" "$(($(grep -c 'badPill: started' "$LOG") > n))" 1; key $ESC; point $AWAY; sleep 0.5
point 1250 17; sleep 0.7; shot Virtual-1 problems; point $AWAY; sleep 0.5

echo "== every edge, and two screens"
for edge in bottom left right; do
    case $edge in bottom) b="\"bottom\": { $bar }"; p="40 783";; left) b="\"side\": { \"left\": { \"top\": [$three], \"bottom\": [\"simple\"] } }"; p="17 30";; right) b="\"side\": { \"right\": { \"top\": [$three], \"bottom\": [\"simple\"] } }"; p="1263 30";; esac
    [ $edge = bottom ] && p="$LIST 783"
    config <<<"{ \"bar\": { $b } }"; sleep 1.8; point 600 400; new; click $p; sleep 0.6; shot Virtual-1 "$edge"; # On a side bar, the tab folds out first, and the card opens from there or with a click.
    heard "$edge" "$([ $edge = bottom ] && echo '1 opened, peek;')1 opened, full"; key $ESC; point 600 400; sleep 0.6; new
done
screen BIG 2560x1440@60 1280x0 1.6; with; V=$(hyprctl monitors -j | python3 -c "import json, sys; print(next(m['x'] for m in json.load(sys.stdin) if m['name'] == 'Virtual-1'))")
click $((V + LIST)) 17; sleep 0.5; heard "a card" "1 opened, peek;1 opened, full"; shot Virtual-1 here; click $((1280 + DRAWING)) 17; sleep 0.8; heard "a card on the other screen closes this one" "1 closed;2 opened, full"
shot BIG big; shot Virtual-1 not-here; ok "here it's closed" "$(same closed not-here 1280x34+0+0)" same; key $ESC; point $AWAY; sleep 0.6; new
click $((1280 + LIST)) 17; sleep 0.5; heard "and one there" "1 opened, peek;1 opened, full"; noscreen BIG; sleep 1; ok "a screen gone with a card open" "$(kill -0 $BAR && layers)" 1

echo "== again and again"
a=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$BAR/smaps_rollup)
for i in $(seq 25); do click $LIST 17; click $DRAWING 17; click $FIELDS 17; ydotool key 1:1 1:0; done; point $AWAY; sleep 1
b=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$BAR/smaps_rollup); ok "75 openings: its memory is level ($a → $b MB)" "$((b < a + 12))" 1
x=$(awk '{print $14+$15}' /proc/$BAR/stat); sleep 4; y=$(awk '{print $14+$15}' /proc/$BAR/stat); ok "and nothing goes on (CPU over 4 s)" "$((y - x))" 0
awk '/^Pss:/{printf "the bar: PSS %.0f MB\n", $2/1024}' /proc/$BAR/smaps_rollup
ok "no pill crashed but the one that should" "$(grep "ended (" "$LOG" | grep -vc badPill)" 0; grep -B3 "recorded: ended" "$LOG"
grep -E "WARNING|CRITICAL|panick|^error" "$LOG" | sort | uniq -c
echo "$BAD failed"
