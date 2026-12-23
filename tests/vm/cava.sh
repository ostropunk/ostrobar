# bash tests/vm/cava.sh: the sound as bars, on the bar and beside the player's cards: the real cava, a sound nobody hears, and a
# stand-in player (mprisapp.py).
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
WAS=$(wpctl inspect @DEFAULT_AUDIO_SINK@ | head -1 | grep -oE '[0-9]+' | head -1)
trap 'end; kill $PLAYS $APP $PHONE 2>/dev/null; wpctl set-default $WAS; pw-cli destroy ostrobar-test-bars >/dev/null; rm -rf "${T:?}"' EXIT
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
listens() { pgrep -fc "^cava -p $T/state/"; }
there() { o bar pills | python3 -c 'import json, sys; print(next((round(p["width"]) for p in json.load(sys.stdin) if p["pill"] == "cava"), 0))'; }
# moves X Y W H: whether two pictures of that part of the screen differ
moves() { for n in 1 2; do timeout 5 grim -g "$1,$2 $3x$4" "$T/$n.png"; sleep 0.3; done; cmp -s "$T/1.png" "$T/2.png" && echo still || echo moves; }
says() { timeout 3 busctl --user call "org.mpris.MediaPlayer2.$1" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player "$2"; }
pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=ostrobar-test-bars media.class=Audio/Sink audio.position=[FL FR] object.linger=true monitor.channel-volumes=true }' >/dev/null
sink() { pw-dump | python3 -c 'import json, sys
for o in json.load(sys.stdin):
    if ((o.get("info") or {}).get("props") or {}).get("node.name") == "ostrobar-test-bars": print(o["id"]); break'; }
until [ -n "$(sink)" ]; do sleep 0.1; done; wpctl set-default "$(sink)"
ffmpeg -v error -f lavfi -i "anoisesrc=color=pink:duration=600:amplitude=0.6" -af "tremolo=f=3:d=0.8" -ar 48000 -ac 2 "$T/noise.wav"
pw-play "$T/noise.wav" & PLAYS=$!
python3 "$REPO/tests/vm/mprisapp.py" browser >"$T/app" 2>&1 & APP=$!
soon 'busctl --user list | grep -c MediaPlayer2.browser' 1 >/dev/null; says browser Pause
bar() { echo "{ $2 \"bar\": { \"$1\": [{ \"player\": $3 }] } }"; }
config <<<"$(bar left '' '["clock", { "cava": { "bars": 12 } }, "music"]')"
begin; point 900 600

echo "== on the bar"
ok "nothing plays: no bars" "$(there) $(listens)" "0 0"
python3 "$REPO/tests/vm/mprisapp.py" kdeconnect.mpris_phone >/dev/null 2>&1 & PHONE=$!
soon 'busctl --user list | grep -c kdeconnect.mpris_phone' 1 >/dev/null; sleep 1; ok "a phone's player doesn't count" "$(there) $(listens)" "0 0"; kill $PHONE
says browser Play; ok "it plays: 12 bars" "$(soon there 76)" 76; ok "and cava listens" "$(soon listens 1)" 1
X=$(o bar pills | python3 -c 'import json, sys; print(next(round(p["x"]) for p in json.load(sys.stdin) if p["pill"] == "cava"))')
ok "they move" "$(soon "moves $X 0 76 30" moves)" moves; shot Virtual-1 cava
echo "== beside the player's cards"
o music peek; sleep 1; shot Virtual-1 cava-peek; ok "taller beside the small one" "$(moves $((X + 10)) 50 56 45)" moves; o music peek; sleep 0.8
o music toggle; sleep 1; shot Virtual-1 cava-full; ok "down the side of the open one" "$(moves $((X + 4)) 250 68 100)" moves
o music toggle; sleep 1; ok "nothing left under the bar" "$(moves $((X + 10)) 50 56 45)" still
echo "== ended and gone"
pkill -f "^cava -p $T/state/"; ok "ended by itself: started again" "$(sleep 5.2; soon listens 1)" 1
says browser Pause; ok "paused: gone" "$(soon there 0) $(soon listens 0)" "0 0"
echo "== other places"
says browser Play
see() { sleep 1.2; o music toggle; sleep 1; shot Virtual-1 "cava-$1"; o music toggle; sleep 0.5; }
config <<<"$(bar right '"theme": "gruvbox/light",' '["music", { "cava": { "direction": "center" } }, "clock"]')"; see right
config <<<'{ "bar": { "bottom": { "left": [{ "player": [{ "cava": { "direction": "down", "bars": 20 } }, "music"] }] } } }'; see bottom
config <<<'{ "bar": { "side": { "left": { "width": "wide", "top": [{ "player": ["cava", "music"] }] } } } }'; see side
config <<<"$(bar left '"reduceMotion": true,' '["cava", "music"]')"; sleep 1.2; ok "little motion: no bars" "$(there) $(soon listens 0)" "0 0"
echo "== what it costs"
config <<<"$(bar left '' '["clock", "cava", "music"]')"; sleep 2
cost() { awk '{ print $14 + $15 }' "/proc/$1/stat"; }
for p in "$(pgrep -x ostrobar)" "$(pgrep -x ostrobar-cava)" "$(pgrep -f "^cava -p $T/state/")"; do N="$N $p"; A="$A $(cost "$p")"; done
sleep 5; for p in $N; do set -- $A; echo "$(cat "/proc/$p/comm"): $((($(cost "$p") - $1) / 5)) % of a core"; shift; A="$*"; done
grep -a 'WARN\|ERROR\|panicked\|CRITICAL\|cava:\|refused' "$LOG" | sort | uniq -c | head; echo "$BAD failed"
