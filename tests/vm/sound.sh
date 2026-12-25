# bash tests/vm/sound.sh: the volume, with outputs of its own that nobody hears: the wheel, the card, the apps, and the level on
# the screen under a fullscreen window.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
DEFAULT_SINK=$(wpctl inspect @DEFAULT_AUDIO_SINK@ | head -1 | grep -oE '[0-9]+' | head -1)
trap 'stop_bar; pkill -x kitty; kill $SOUND_PID $RECORDER_PID $FOCUS_RECORDER_PID 2>/dev/null; wpctl set-default $DEFAULT_SINK; for output in one two; do pw-cli destroy ostrobar-test-$output >/dev/null; done; rm -rf "${TEST_DIR:?}"' EXIT
create_output() { pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=ostrobar-test-$1 node.description=\"$2\" media.class=Audio/Sink audio.position=[FL FR] object.linger=true monitor.channel-volumes=true }" >/dev/null; }
pipewire_id() { pw-dump | python3 -c 'import json, sys
for node in json.load(sys.stdin):
    properties = (node.get("info") or {}).get("props") or {}
    if sys.argv[1] in (properties.get("node.name"), properties.get("application.name")) and "media.class" in properties: print(node["id"]); break' "$1"; }
# output_volume NAME: the volume of each channel in %, and whether the output is muted
# Look for the id in the whole list, because `pw-dump ID` left out Props the first time after the computer had started.
output_volume() { pw-dump | python3 -c 'import json, sys
node = next(node for node in json.load(sys.stdin) if node["id"] == int(sys.argv[1]))
props = [props for props in node["info"]["params"]["Props"] if "channelVolumes" in props][0]
print(*(round(volume ** (1 / 3) * 100) for volume in props["channelVolumes"]), "muted" if props["mute"] else "", end="")' "$(pipewire_id "$1")" | sed 's/ $//'; }
default_output() { wpctl inspect @DEFAULT_AUDIO_SINK@ | grep -o 'ostrobar-test-[a-z]*' | head -1; }
level_listener_count() { pgrep -fc 'node.name=ostrobar-level'; }
create_output one "First"; create_output two "Second"; sleep 1
wpctl set-default $(pipewire_id ostrobar-test-one); sleep 0.5; wpctl set-volume $(pipewire_id ostrobar-test-one) 0.5
write_config <<<'{ "bar": { "right": ["sound"] }, "hoverPeek": true }'
record_focus; start_bar

echo "== the tab"
watcher_count() { pgrep -fc 'pw-dump --monitor'; }; expect "one program watches PipeWire" "$(watcher_count)" 1
expect "the tab says the volume in words" "$(tab_text sound)" "button: Sound: 50%"
screenshot Virtual-1 sound
move_cursor $(tab_center sound); scroll_wheel 1; expect "the wheel: 5 % up" "$(output_volume ostrobar-test-one)" "55 55"
scroll_wheel -1; scroll_wheel -1; expect "the wheel down lowers the volume by 5 % each step" "$(output_volume ostrobar-test-one)" "45 45"
pw-cli set-param $(pipewire_id ostrobar-test-one) Props '{ channelVolumes: [0.216, 0.027] }' >/dev/null; sleep 0.6
scroll_wheel 1; expect "the balance stays" "$(output_volume ostrobar-test-one)" "67 33"
timeout 5 ydotool click 0xC2 >/dev/null; sleep 0.6; expect "the middle button mutes" "$(output_volume ostrobar-test-one)" "67 33 muted"
move_cursor 600 600; sleep 1; screenshot Virtual-1 sound-muted
move_cursor $(tab_center sound); scroll_wheel 1; expect "louder: it's heard again" "$(output_volume ostrobar-test-one)" "73 37"
move_cursor 600 600; sleep 1; expect "nothing on the screen: the bar's seen" "$(indicator_count)" 0

echo "== the card"
expect "the microphone isn't listened to" "$(level_listener_count)" 0
head -c 40000000 /dev/zero >"$TEST_DIR/silence"
pw-play --raw --rate 48000 --channels 2 --format s16 -P '{ application.name=Player media.name="A tune" }' "$TEST_DIR/silence" & SOUND_PID=$!
# WirePlumber remembers the volumes from the last time.
sleep 0.5; wpctl set-volume $(pipewire_id Player) 1; wpctl set-volume $(pipewire_id ostrobar-test-one) 0.9; wpctl set-volume $(pipewire_id ostrobar-test-two) 0.4; sleep 0.5
click $(tab_center sound); sleep 1; expect "a click on the tab opens the sound card" "$(card_state)" '"open":"full"'
expect "its level is heard meanwhile" "$(wait_until level_listener_count 1)" 1
screenshot Virtual-1 sound-card
move_focus_to "slider: First" $TAB >/dev/null; expect "the keyboard reaches the output's slider" "$(focused)" "slider: First"
press_key $RIGHT $RIGHT $RIGHT; expect "→: past 100 %" "$(output_volume ostrobar-test-one)" "105 105"
screenshot Virtual-1 sound-over
expect "the keyboard's still there" "$(focused)" "slider: First"
for _ in $(seq 10); do press_key $RIGHT; done; expect "not past 150" "$(output_volume ostrobar-test-one)" "150 150"
press_key $LEFT; expect "← lowers the output's volume by 5 %" "$(output_volume ostrobar-test-one)" "145 145"
expect "the app that plays has a mute button" "$(move_focus_to "Mute: Player" $TAB)" "button: Mute: Player"
press_key $SPACE; expect "muted by itself" "$(output_volume Player) $(output_volume ostrobar-test-one)" "100 100 muted 145 145"; expect "and the button says what it does now" "$(focused)" "button: Unmute: Player"
press_key $TAB $LEFT; expect "its own volume, and it's heard again" "$(output_volume Player) $(output_volume ostrobar-test-one)" "95 95 145 145"
move_focus_to "Second" $TAB >/dev/null; press_key $SPACE; expect "another output, chosen" "$(wait_until default_output ostrobar-test-two)" ostrobar-test-two
sleep 0.5; expect "the microphone is as it was" "$(level_listener_count)" 1; screenshot Virtual-1 sound-chosen
pw-record -P '{ application.name=Recorder }' "$TEST_DIR/rec.wav" 2>/dev/null & RECORDER_PID=$!; sleep 1; screenshot Virtual-1 sound-recorded
press_key $ESC; expect "closed: not listened to" "$(wait_until level_listener_count 0)" 0
expect "the recording, in words" "$(tab_text sound)" "button: Sound, microphone in use: 40%"
kill $RECORDER_PID; move_cursor 600 600; sleep 0.5

echo "== under a fullscreen window"
kitty --title Full >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "maximized" })' >/dev/null; sleep 0.8
wpctl set-volume $(pipewire_id ostrobar-test-two) 0.3; sleep 0.5; expect "maximised: the bar's seen" "$(indicator_count)" 0
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "fullscreen" })' >/dev/null; sleep 0.8
wpctl set-volume $(pipewire_id ostrobar-test-two) 0.4; expect "the level shows" "$(wait_until indicator_count 1)" 1
sleep 0.3; screenshot Virtual-1 sound-indicator
wpctl set-mute $(pipewire_id ostrobar-test-two) 1; sleep 0.4; screenshot Virtual-1 sound-indicator-muted
expect "the level on the screen goes after a moment" "$(wait_until indicator_count 0)" 0
write_config <<<'{ "bar": { "right": [{ "sound": { "showChanges": false, "level": false } }] }, "hoverPeek": true }'; sleep 1.5
wpctl set-mute $(pipewire_id ostrobar-test-two) 0; sleep 0.5; expect "\"showChanges\": false: nothing" "$(indicator_count)" 0
pkill -x kitty; sleep 0.8; screenshot Virtual-1 sound-icon

echo "== PipeWire started anew"
systemctl --user restart pipewire wireplumber; sleep 2; create_output one "First"; sleep 1; wpctl set-default $(pipewire_id ostrobar-test-one); sleep 0.5
wpctl set-volume $(pipewire_id ostrobar-test-one) 0.5; sleep 0.5; move_cursor $(tab_center sound); scroll_wheel 1; expect "it's followed again" "$(output_volume ostrobar-test-one)" "55 55"
stop_bar; sleep 0.5; expect "nothing left running" "$(watcher_count)" 0
finish 'sound: PipeWire: pw-dump has ended'
