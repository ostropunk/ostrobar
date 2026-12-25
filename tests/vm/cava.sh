# bash tests/vm/cava.sh: the sound as bars, on the bar and beside the player's cards: the real cava, a sound nobody hears, and a
# stand-in player (mprisapp.py).
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
DEFAULT_SINK=$(wpctl inspect @DEFAULT_AUDIO_SINK@ | head -1 | grep -oE '[0-9]+' | head -1)
trap 'stop_bar; kill $SOUND_PID $PLAYER_PID $PHONE_PLAYER_PID 2>/dev/null; wpctl set-default $DEFAULT_SINK; pw-cli destroy ostrobar-test-bars >/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
cava_count() { pgrep -fc "^cava -p $TEST_DIR/state/"; }
cava_tab_width() { tab_value cava 'round(tab["width"]) if tab else 0'; }
# motion_state X Y W H: whether two pictures of that part of the screen differ
motion_state() { for frame in 1 2; do timeout 5 grim -g "$1,$2 $3x$4" "$TEST_DIR/$frame.png"; sleep 0.3; done; cmp -s "$TEST_DIR/1.png" "$TEST_DIR/2.png" && echo still || echo moves; }
control_player() { timeout 3 busctl --user call "org.mpris.MediaPlayer2.$1" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player "$2"; }
pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=ostrobar-test-bars media.class=Audio/Sink audio.position=[FL FR] object.linger=true monitor.channel-volumes=true }' >/dev/null
test_sink_id() { pw-dump | python3 -c 'import json, sys
for node in json.load(sys.stdin):
    if ((node.get("info") or {}).get("props") or {}).get("node.name") == "ostrobar-test-bars": print(node["id"]); break'; }
until [ -n "$(test_sink_id)" ]; do sleep 0.1; done; wpctl set-default "$(test_sink_id)"
ffmpeg -v error -f lavfi -i "anoisesrc=color=pink:duration=600:amplitude=0.6" -af "tremolo=f=3:d=0.8" -ar 48000 -ac 2 "$TEST_DIR/noise.wav"
pw-play "$TEST_DIR/noise.wav" & SOUND_PID=$!
python3 "$REPO/tests/vm/mprisapp.py" browser >"$TEST_DIR/app" 2>&1 & PLAYER_PID=$!
wait_until 'busctl --user list | grep -c MediaPlayer2.browser' 1 >/dev/null; control_player browser Pause
bar_config() { echo "{ $2 \"bar\": { \"$1\": [{ \"player\": $3 }] } }"; }
write_config <<<"$(bar_config left '' '["clock", { "cava": { "bars": 12 } }, "music"]')"
start_bar; move_cursor 900 600

echo "== on the bar"
expect "nothing plays: no bars" "$(cava_tab_width) $(cava_count)" "0 0"
python3 "$REPO/tests/vm/mprisapp.py" kdeconnect.mpris_phone >/dev/null 2>&1 & PHONE_PLAYER_PID=$!
wait_until 'busctl --user list | grep -c kdeconnect.mpris_phone' 1 >/dev/null; sleep 1; expect "a phone's player doesn't count" "$(cava_tab_width) $(cava_count)" "0 0"; kill $PHONE_PLAYER_PID
control_player browser Play; expect "it plays: 12 bars" "$(wait_until cava_tab_width 76)" 76; expect "and cava listens" "$(wait_until cava_count 1)" 1
CAVA_X=$(tab_value cava 'round(tab["x"])')
expect "the bars move while music plays" "$(wait_until "motion_state $CAVA_X 0 76 30" moves)" moves; screenshot Virtual-1 cava
echo "== beside the player's cards"
ostrobar music peek; sleep 1; screenshot Virtual-1 cava-peek; expect "taller beside the small one" "$(motion_state $((CAVA_X + 10)) 50 56 45)" moves; ostrobar music peek; sleep 0.8
ostrobar music toggle; sleep 1; screenshot Virtual-1 cava-full; expect "down the side of the open one" "$(motion_state $((CAVA_X + 4)) 250 68 100)" moves
ostrobar music toggle; sleep 1; expect "nothing left under the bar" "$(motion_state $((CAVA_X + 10)) 50 56 45)" still
echo "== ended and gone"
pkill -f "^cava -p $TEST_DIR/state/"; expect "ended by itself: started again" "$(sleep 5.2; wait_until cava_count 1)" 1
control_player browser Pause; expect "when the music pauses, the pill leaves the bar and cava ends" "$(wait_until cava_tab_width 0) $(wait_until cava_count 0)" "0 0"
echo "== other places"
control_player browser Play
screenshot_player_card() { sleep 1.2; ostrobar music toggle; sleep 1; screenshot Virtual-1 "cava-$1"; ostrobar music toggle; sleep 0.5; }
write_config <<<"$(bar_config right '"theme": "gruvbox/light",' '["music", { "cava": { "direction": "center" } }, "clock"]')"; screenshot_player_card right
write_config <<<'{ "bar": { "bottom": { "left": [{ "player": [{ "cava": { "direction": "down", "bars": 20 } }, "music"] }] } } }'; screenshot_player_card bottom
write_config <<<'{ "bar": { "side": { "left": { "width": "wide", "top": [{ "player": ["cava", "music"] }] } } } }'; screenshot_player_card side
write_config <<<"$(bar_config left '"reduceMotion": true,' '["cava", "music"]')"; sleep 1.2; expect "little motion: no bars" "$(cava_tab_width) $(wait_until cava_count 0)" "0 0"
echo "== what it costs"
write_config <<<"$(bar_config left '' '["clock", "cava", "music"]')"; sleep 2
cpu_ticks() { awk '{ print $14 + $15 }' "/proc/$1/stat"; }
for pid in "$(pgrep -x ostrobar)" "$(pgrep -x ostrobar-cava)" "$(pgrep -f "^cava -p $TEST_DIR/state/")"; do PIDS="$PIDS $pid"; TICKS="$TICKS $(cpu_ticks "$pid")"; done
sleep 5; for pid in $PIDS; do set -- $TICKS; echo "$(cat "/proc/$pid/comm"): $((($(cpu_ticks "$pid") - $1) / 5)) % of a core"; shift; TICKS="$*"; done
grep -a 'WARN\|ERROR\|panicked\|CRITICAL\|cava:\|refused' "$BAR_LOG" | sort | uniq -c | head; echo "$FAILED_COUNT failed"
