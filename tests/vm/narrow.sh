# bash tests/vm/narrow.sh: a bar with too little room: what gives way, the second row, scrolling; and a side bar's fold-out.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; noscreen W; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,giver} "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial; : >"$HEARD"
e() { echo "{ \"example\": { \"text\": \"$1\" ${2:+, $2} } }"; }
rows="\"left\": [\"giver\", { \"first\": [$(e 'A rather long title'), $(e Cava '"optional": true')] }, { \"second\": [$(e 'Another one here')] }],
 \"center\": [{ \"lists\": [{ \"recorded\": { \"play\": \"list\" } }, { \"recorded\": { \"play\": \"drawing\" } }] }, { \"mid\": [$(e 'In the middle')], \"anchor\": true }],
 \"right\": [{ \"third\": [$(e 'Third from the end')] }, \"simple\", { \"last\": [$(e End)] }]"
with() { config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"left\", \"monitors\": { \"Virtual-1\": false }, \"bar\": { $rows }, \"giveWay\": [\"shrink first\", \"shrink third\", \"hide second\"] ${1:+, $1} }"; sleep 1.6; }
wide() { timeout 5 hyprctl eval "hl.monitor({output=\"W\", mode=\"$1x800@60\", position=\"4000x0\", scale=1})" >/dev/null; sleep 1.6; }
p() { timeout 5 "$BIN" bar pills | python3 -c "
import json, sys
P = sorted((p for p in json.load(sys.stdin) if p['screen'] == 'W'), key=lambda p: (p['y'] > 20, p['x']))
$1"; }
short='print(" ".join(p["pill"] + ":" + str(round(p["width"])) for p in P))'
line='print(sum(1 for p in P if p["y"] < 20), sum(1 for p in P if p["y"] > 20))'
fits='print(P[0]["x"] >= 0 and all(a["x"] + a["width"] <= b["x"] + 0.5 for a, b in zip(P, P[1:]) if a["y"] == b["y"]) and max(p["x"] + p["width"] for p in P) <= '
at() { p "print(next(round(p['x'] + p['width'] / 2) for p in P if p['pill'] == '$1'))"; }

screen W 2000x800@60 4000x0; with; begin; sleep 1; wide 2000; point 5000 600
echo "== less and less room"; echo "     $(p "$short")"
ok "room for all" "$(p "$line")" "10 0"; shot W 2000
for w in 1300 1150 1000 850 700 560 420; do wide $w; shot W $w; ok "$w: nothing on top of anything, nor outside" "$(p "$fits $w)")" True; echo "     $(p "$short")"; done
wide 2000; ok "and all back" "$(p "$line")" "10 0"; shot W back; ok "as it was" "$(for f in 2000 back; do magick "$SHOTS/$f.png" -crop 2000x40+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1

echo "== the second row"
wide 420; x=$(at more); point $((4000 + x)) 17; sleep 0.4; shot W more; ok "the pointer on ⋯ opens it" "$(p "$line" | awk '{print ($2 > 1)}')" 1
point $((4000 + x)) 50; sleep 0.8; ok "it stays with the pointer in it" "$(p "$line" | awk '{print ($2 > 1)}')" 1; point 4300 600; sleep 0.8; ok "and closes after it" "$(p "$line" | awk '{print $2}')" 0
click $((4000 + x)) 17; point 4300 600; sleep 0.8; ok "a click keeps it open" "$(p "$line" | awk '{print ($2 > 1)}')" 1
read -r lx ly < <(p "p = [p for p in P if p['pill'] == 'recorded' or p['pill'] == 'simple'][-1]; print(round(p['x'] + p['width'] / 2), round(p['y'] + p['height'] / 2))"); : >"$HEARD"; click $((4000 + lx)) $ly; sleep 0.7; shot W more-card; ok "a card opens from there" "$(p 'print([p["open"] for p in P if p["open"]])')" "['full']"
ydotool key 1:1 1:0; sleep 0.4; click $((4000 + x)) 17; point 4300 600; sleep 0.8; ok "and a click closes it" "$(p "$line" | awk '{print $2}')" 0
"$BIN" bar nav; sleep 0.5; shot W nav; ok "with the keyboard it's open" "$(p "$line" | awk '{print ($2 > 1)}')" 1; for _ in $(seq 8); do ydotool key 106:1 106:0; sleep 0.1; done; sleep 0.3; shot W nav-below; ydotool key 1:1 1:0; sleep 0.6; ok "and closed after" "$(p "$line" | awk '{print $2}')" 0

echo "== scrolling instead"
with '"overflow": "scroll"'; wide 700; shot W scroll-0; ok "no second row" "$(p "$line")" "9 0"; a=$(at giver)
point 4300 17; for _ in 1 2 3; do ydotool mousemove -w -x 0 -y -1; sleep 0.1; done; sleep 0.4; shot W scroll-1; b=$(at giver); ok "the wheel goes along it ($a → $b)" "$((b != a))" 1
for _ in $(seq 30); do ydotool mousemove -w -x 0 -y -1; done; sleep 0.4; shot W scroll-2; ok "to its end, not past it" "$(p 'print(692 <= max(p["x"] + p["width"] for p in P) <= 700 or 0 <= P[0]["x"] <= 12)')" True
"$BIN" bar nav; sleep 0.4; ydotool key 105:1 105:0; sleep 0.5; shot W scroll-nav; ok "the keyboard brings its pill into sight" "$(p 'print(P[-1]["x"] + P[-1]["width"] <= 700)')" True; ydotool key 1:1 1:0

echo "== yielding"
config <<<"{ \"monitors\": { \"Virtual-1\": false }, \"bar\": { \"left\": [\"giver\", { \"example\": { \"text\": \"Title\", \"yields\": true } }, \"simple\"] } }"; wide 1280; ok "there" "$(p "$line")" "3 0"; "$BIN" giver open >/dev/null; sleep 0.5; ok "aside while another's pinned" "$(p "$line")" "2 0"; "$BIN" giver close >/dev/null; sleep 0.5; ok "and back" "$(p "$line")" "3 0"

echo "== folded out beside the bar"
for edge in left right; do
    config <<<"{ \"keyboardPeek\": true, \"keyboardStart\": \"left\", \"monitors\": { \"Virtual-1\": false }, \"bar\": { \"side\": { \"$edge\": { \"top\": [$(e 'Folded out'), { \"recorded\": { \"play\": \"list\" } }], \"bottom\": [\"simple\"] } } } }"; sleep 2; : >"$HEARD"
    read -r x y < <(p "p = [p for p in P if p['pill'] == 'recorded'][0]; print(round(p['x'] + p['width'] / 2), round(p['y'] + p['height'] / 2))"); in=$([ $edge = left ] && echo 45 || echo -45)
    point 4600 600; shot W "$edge-closed"; point $((4000 + x)) $y; sleep 0.7; shot W "$edge-fold"; ok "$edge: on the tab it folds out, no card yet" "$(grep -c opened "$HEARD")" 0
    point $((4000 + x + in)) $y; sleep 0.7; shot W "$edge-peek"; ok "past it the card opens" "$(grep -c '"peek"' "$HEARD")" 1; point 4600 600; sleep 0.9
    point $((4000 + x)) $y; sleep 0.3; click $((4000 + x + in / 2)) $y; sleep 0.6; ok "a click on it pins" "$(grep -c '"full"' "$HEARD")" 1; ydotool key 1:1 1:0; point 4600 600; sleep 0.6
    "$BIN" bar nav; sleep 0.5; shot W "$edge-nav"; ydotool key 1:1 1:0; sleep 0.4; shot W "$edge-after"; ok "and it's gone after" "$(for f in "$edge-closed" "$edge-after"; do magick "$SHOTS/$f.png" -crop 1280x300+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
done
grep -E "WARNING|CRITICAL|panick|^error" "$LOG" | sort | uniq -c | head
echo "$BAD failed"
