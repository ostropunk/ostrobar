# bash tests/vm/sound.sh: the volume, with outputs of its own that nobody hears: the wheel, the card, the apps, and the level on
# the screen under a fullscreen window.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
WAS=$(wpctl inspect @DEFAULT_AUDIO_SINK@ | head -1 | grep -oE '[0-9]+' | head -1)
trap 'end; pkill -x kitty; kill $PLAYS $RECORDS $LISTENS 2>/dev/null; wpctl set-default $WAS; for o in one two; do pw-cli destroy ostrobar-test-$o >/dev/null; done; rm -rf "${T:?}"' EXIT
output() { pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=ostrobar-test-$1 node.description=\"$2\" media.class=Audio/Sink audio.position=[FL FR] object.linger=true monitor.channel-volumes=true }" >/dev/null; }
id() { pw-dump | python3 -c 'import json, sys
for o in json.load(sys.stdin):
    p = (o.get("info") or {}).get("props") or {}
    if sys.argv[1] in (p.get("node.name"), p.get("application.name")) and "media.class" in p: print(o["id"]); break' "$1"; }
# vol NAME: the volume of each channel in %, and whether the output is muted
# Look for the id in the whole list, because `pw-dump ID` left out Props the first time after the computer had started.
vol() { pw-dump | python3 -c 'import json, sys
one = next(o for o in json.load(sys.stdin) if o["id"] == int(sys.argv[1]))
p = [p for p in one["info"]["params"]["Props"] if "channelVolumes" in p][0]
print(*(round(v ** (1 / 3) * 100) for v in p["channelVolumes"]), "muted" if p["mute"] else "", end="")' "$(id "$1")" | sed 's/ $//'; }
default() { wpctl inspect @DEFAULT_AUDIO_SINK@ | grep -o 'ostrobar-test-[a-z]*' | head -1; }
wheel() { timeout 5 ydotool mousemove --wheel -x 0 -y $1 >/dev/null; sleep 0.6; }
at() { o bar pills | python3 -c 'import json, sys
t = [p for p in json.load(sys.stdin) if p["pill"] == "sound"][0]
print(int(t["x"] + t["width"] / 2), int(t["y"] + t["height"] / 2))'; }
hears() { pgrep -fc 'node.name=ostrobar-level'; }
shows() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-indicator'; }
# soon WHAT IS: waits for a value for up to 5 s
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
output one "First"; output two "Second"; sleep 1
wpctl set-default $(id ostrobar-test-one); sleep 0.5; wpctl set-volume $(id ostrobar-test-one) 0.5
config <<<'{ "bar": { "right": ["sound"] }, "hoverPeek": true }'
listen; begin

echo "== the tab"
ok "in words" "$(o bar navTo sound >/dev/null; sleep 0.6; on; key $ESC)" "button: Sound: 50%"
shot Virtual-1 sound
point $(at); wheel 1; ok "the wheel: 5 % up" "$(vol ostrobar-test-one)" "55 55"
wheel -1; wheel -1; ok "and down" "$(vol ostrobar-test-one)" "45 45"
pw-cli set-param $(id ostrobar-test-one) Props '{ channelVolumes: [0.216, 0.027] }' >/dev/null; sleep 0.6
wheel 1; ok "the balance stays" "$(vol ostrobar-test-one)" "67 33"
timeout 5 ydotool click 0xC2 >/dev/null; sleep 0.6; ok "the middle button mutes" "$(vol ostrobar-test-one)" "67 33 muted"
point 600 600; sleep 1; shot Virtual-1 sound-muted
point $(at); wheel 1; ok "louder: it's heard again" "$(vol ostrobar-test-one)" "73 37"
point 600 600; sleep 1; ok "nothing on the screen: the bar's seen" "$(shows)" 0

echo "== the card"
ok "the microphone isn't listened to" "$(hears)" 0
head -c 40000000 /dev/zero >"$T/silence"
pw-play --raw --rate 48000 --channels 2 --format s16 -P '{ application.name=Player media.name="A tune" }' "$T/silence" & PLAYS=$!
# WirePlumber remembers the volumes from the last time.
sleep 0.5; wpctl set-volume $(id Player) 1; wpctl set-volume $(id ostrobar-test-one) 0.9; wpctl set-volume $(id ostrobar-test-two) 0.4; sleep 0.5
click $(at); sleep 1; ok "open" "$(open)" '"open":"full"'
ok "its level is heard meanwhile" "$(soon hears 1)" 1
shot Virtual-1 sound-card
reach "slider: First" $TAB >/dev/null; ok "the output" "$(on)" "slider: First"
key $RIGHT $RIGHT $RIGHT; ok "→: past 100 %" "$(vol ostrobar-test-one)" "105 105"
shot Virtual-1 sound-over
ok "the keyboard's still there" "$(on)" "slider: First"
for _ in $(seq 10); do key $RIGHT; done; ok "not past 150" "$(vol ostrobar-test-one)" "150 150"
key $LEFT; ok "←" "$(vol ostrobar-test-one)" "145 145"
ok "the app" "$(reach "Mute: Player" $TAB)" "button: Mute: Player"
key $SPACE; ok "muted by itself" "$(vol Player) $(vol ostrobar-test-one)" "100 100 muted 145 145"; ok "and the button says what it does now" "$(on)" "button: Unmute: Player"
key $TAB $LEFT; ok "its own volume, and it's heard again" "$(vol Player) $(vol ostrobar-test-one)" "95 95 145 145"
reach "Second" $TAB >/dev/null; key $SPACE; ok "another output, chosen" "$(soon default ostrobar-test-two)" ostrobar-test-two
sleep 0.5; ok "the microphone is as it was" "$(hears)" 1; shot Virtual-1 sound-chosen
pw-record -P '{ application.name=Recorder }' "$T/rec.wav" 2>/dev/null & RECORDS=$!; sleep 1; shot Virtual-1 sound-recorded
key $ESC; ok "closed: not listened to" "$(soon hears 0)" 0
ok "the recording, in words" "$(o bar navTo sound >/dev/null; sleep 0.6; on; key $ESC)" "button: Sound, microphone in use: 40%"
kill $RECORDS; point 600 600; sleep 0.5

echo "== under a fullscreen window"
kitty --title Full >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "maximized" })' >/dev/null; sleep 0.8
wpctl set-volume $(id ostrobar-test-two) 0.3; sleep 0.5; ok "maximised: the bar's seen" "$(shows)" 0
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "fullscreen" })' >/dev/null; sleep 0.8
wpctl set-volume $(id ostrobar-test-two) 0.4; ok "the level shows" "$(soon shows 1)" 1
sleep 0.3; shot Virtual-1 sound-indicator
wpctl set-mute $(id ostrobar-test-two) 1; sleep 0.4; shot Virtual-1 sound-indicator-muted
ok "and goes" "$(soon shows 0)" 0
config <<<'{ "bar": { "right": [{ "sound": { "osd": false, "level": false } }] }, "hoverPeek": true }'; sleep 1.5
wpctl set-mute $(id ostrobar-test-two) 0; sleep 0.5; ok "\"osd\": false: nothing" "$(shows)" 0
pkill -x kitty; sleep 0.8; shot Virtual-1 sound-icon

echo "== PipeWire started anew"
systemctl --user restart pipewire wireplumber; sleep 2; output one "First"; sleep 1; wpctl set-default $(id ostrobar-test-one); sleep 0.5
wpctl set-volume $(id ostrobar-test-one) 0.5; sleep 0.5; point $(at); wheel 1; ok "it's followed again" "$(vol ostrobar-test-one)" "55 55"
end; sleep 0.5; ok "nothing left running" "$(pgrep -fc 'pw-dump --monitor')" 0
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
