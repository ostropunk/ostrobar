# bash tests/vm/music.sh: the playing track, its cards and commands: the real MPD with made-up tracks nobody hears, and another player.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $MPD $MPRIS $APP 2>/dev/null; rm -rf "${T:?}"' EXIT
# soon COMMAND WANTED: runs COMMAND until it prints WANTED, for up to 6 s, and prints what it said last
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
export MPD_HOST=127.0.0.1 MPD_PORT=6611
# mpd COMMAND…: sends a command to MPD and prints the answer
mpd_() { python3 -c 'import socket, sys
s = socket.create_connection(("127.0.0.1", 6611), 5); f = s.makefile("rw"); f.readline()
for c in sys.argv[1:]:
    f.write(c + "\n"); f.flush()
    while not (l := f.readline().rstrip()).startswith(("OK", "ACK")) and l: print(l)
    if l.startswith("ACK"): print(l)' "$@"; }
is() { mpd_ status | sed -n "s/^$1: //p"; }
where() { o bar pills | python3 -c 'import json, sys
t = next(p for p in json.load(sys.stdin) if p["pill"] == "music"); print(round(t["x"] + '"$1"'), round(t["y"] + t["height"] / 2))'; }
card() { o bar pills | python3 -c 'import json, sys; print(next(p for p in json.load(sys.stdin) if p["pill"] == "music")["open"])'; }

M=$T/music; mkdir -p "$M" "$T/mpd/playlists"
for i in $(seq 1 30); do
    name=$(printf 'Track %02d' "$i"); [ "$i" = 2 ] && name="A title that is so long that it never fits on the bar, nor in a card beside its buttons"
    echo "file '$M/$i.flac'" >>"$T/all"
    ffmpeg -v error -f lavfi -i "sine=frequency=$((200 + i * 20)):duration=240" -ar 44100 -sample_fmt s16 -metadata title="$name" \
        -metadata artist="Made-up Band" -metadata album="Nothing Real" -metadata date=1999 -metadata track="$i" "$M/$(printf %02d "$i").flac" &
    [ $((i % 4)) = 0 ] && wait
done; wait
magick -size 600x600 gradient:'#d08020'-'#204080' -fill white -draw 'circle 300,300 300,180' "$M/cover.jpg"
cat >"$T/mpd.conf" <<C
music_directory "$M"
playlist_directory "$T/mpd/playlists"
db_file "$T/mpd/db"
state_file "$T/mpd/state"
bind_to_address "127.0.0.1"
port "6611"
audio_output {
    type "null"
    name "nobody"
}
C
mpd --no-daemon "$T/mpd.conf" >"$T/mpd.log" 2>&1 & MPD=$!
[ "$(soon 'mpd_ stats 2>/dev/null | sed -n "s/^songs: //p"' 30)" = 30 ] || { echo "MPD hasn't the tracks"; cat "$T/mpd.log"; exit 1; }
mpd_ 'add "/"' 'save "Evening"' clear 'findadd title "Track 01"' 'save "One"' clear 'load "Evening"' 'play 0' 'pause 1'
mpd-mpris -host 127.0.0.1 -port 6611 >"$T/mpris.log" 2>&1 & MPRIS=$!

config <<<'{ "bar": { "left": [{ "player": ["clock", "music"] }] }, "hoverPeek": true }'
begin; point 900 600
[ "$(soon 'o bar pills | grep -c "\"music\""' 1)" = 1 ] || { echo "no music on the bar"; cat "$LOG"; exit 1; }
echo "== the tab and the commands"
ok "it's paused" "$(soon 'o music playState' paused)" paused
shot Virtual-1 music-paused
ok "playPause says what it's then" "$(o music playPause)" playing; ok "and it plays" "$(soon 'is state' play)" play
ok "setPlaying false" "$(o music setPlaying false)" paused; ok "paused" "$(soon 'is state' pause)" pause
ok "nothing else than true or false" "$(o music setPlaying maybe | tail -1)" "ostrobar: true or false"
o music setPlaying true >/dev/null; soon 'is state' play >/dev/null
o music next >/dev/null; ok "next" "$(soon 'is song' 1)" 1; sleep 0.5; shot Virtual-1 music-long
sleep 4; shot Virtual-1 music-long-moved
o music previous >/dev/null; ok "previous" "$(soon 'is song' 0)" 0

echo "== the pointer"
PLAY=$(where '9 + 14 + 6 + 5'); REST=$(where 't["width"] - 30')
click $PLAY; ok "its own part of the tab: paused" "$(soon 'is state' pause)" pause; sleep 0.6; ok "and no card" "$(card)" None
click $PLAY; soon 'is state' play >/dev/null
point 900 600; click $REST 0xC2; ok "the middle button" "$(soon 'is state' pause)" pause
point $REST; ok "resting on it: its card" "$(soon card peek)" peek; sleep 0.6; shot Virtual-1 music-peek
timeout 5 ydotool click 0xC2 >/dev/null; ok "the middle button on that too" "$(soon 'is state' play)" play
point 900 600; ok "away: gone" "$(soon card None)" None; sleep 0.5
for i in 1 2 3 4; do :; done; click $REST; for i in 1 2 3 4; do shot Virtual-1 "music-grows-$i"; done
ok "a click: the player" "$(soon card full)" full; sleep 0.8; shot Virtual-1 music-full

echo "== its keys"
key $SPACE; ok "Space" "$(soon 'is state' pause)" pause
key $RIGHT; ok "→: the next track" "$(soon 'is song' 1)" 1; key $LEFT; ok "←: the one before" "$(soon 'is song' 0)" 0
key $ESC; ok "Esc closes it" "$(soon card None)" None
listen; ok "the tab says whether it plays" "$(o bar navTo music >/dev/null; sleep 0.6; on | sed 's/playing\|paused/STATE/'; key $ESC)" "button: Music: STATE, Made-up Band, Track 01"
o music toggle; soon card full >/dev/null; sleep 0.5
to "*Shuffle*"; key $SPACE; ok "shuffle" "$(soon 'is random' 1)" 1; key $SPACE; ok "and not" "$(soon 'is random' 0)" 0
to "*Repeat*"; key $SPACE; ok "repeat" "$(soon 'is repeat' 1)" 1; key $SPACE; ok "one" "$(soon 'is single' 1)" 1; ok "and it says so" "$(soon on "toggle button: Repeat one track")" "toggle button: Repeat one track"
shot Virtual-1 music-repeat-one
key $SPACE; ok "off" "$(soon 'echo "$(is repeat)$(is single)"' 00)" 00
to "*Position*"; B=$(is elapsed); key $RIGHT; ok "→ on its line: 5 s on" "$(soon 'python3 -c "print(4 < $(is elapsed) - $B < 7)"' True)" True
to "*Queue"; until on | grep -q '^group\|^list\|Track'; do key $TAB; [ $((N += 1)) -gt 8 ] && break; done
key $DOWN $DOWN $ENTER; ok "the third of the queue" "$(soon 'is song' 2)" 2; sleep 0.4; shot Virtual-1 music-queue
to "*Playlists*"; key $SPACE; sleep 0.4; shot Virtual-1 music-playlists
# The keyboard also stops at the text beside it, so go past that.
for _ in 1 2 3; do key $TAB; on | grep -q "^grouping" && break; done
key $DOWN $ENTER; ok "a playlist in its place" "$(soon 'is playlistlength' 1)" 1; ok "that plays" "$(soon 'is state' play)" play
sleep 0.4; shot Virtual-1 music-one
to "*Queue*"; until [[ "$(on)" != *Playlists* ]]; do key $TAB; done
key $ESC; soon card None >/dev/null
mpd_ clear 'load "Evening"' 'play 14'; soon 'is song' 14 >/dev/null; o music toggle; soon card full >/dev/null; sleep 0.8; shot Virtual-1 music-middle
# The current track is in the middle of the queue, so the row above it is the previous one.
point 700 192; timeout 5 ydotool click 0xC0 >/dev/null; ok "a click on a track plays it" "$(soon '[ "$(is song)" != 14 ] && echo other' other)" other
point 328 386; timeout 5 ydotool click 0xC0 >/dev/null; sleep 0.8; shot Virtual-1 music-alone
ok "without the queue, and that's kept" "$(cat "$T"/state/*/pills/music/music.json)" '{"showQueue":false}'
timeout 5 ydotool click 0xC0 >/dev/null; sleep 0.3
o music toggle; ok "toggle closes it" "$(soon card None)" None

echo "== another player"
python3 "$REPO/tests/vm/mprisapp.py" browser >"$T/app" 2>&1 & APP=$!
mpd_ 'pause 1'; soon 'wc -l <"$T/app"' 0 >/dev/null; sleep 1
ok "the one that plays" "$(o music playPause)" paused; ok "is asked" "$(soon 'tail -1 "$T/app"' Paused)" Paused
o music playPause >/dev/null; soon 'is state' play >/dev/null; mpd_ 'pause 1'; sleep 0.5
timeout 3 busctl --user call org.mpris.MediaPlayer2.browser /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Play; sleep 0.6
o music toggle; soon card full >/dev/null; sleep 0.8; shot Virtual-1 music-other; o music toggle
kill $APP; mpd_ stop; kill $MPRIS; ok "none at all" "$(soon 'o music playState' 'no player')" "no player"
sleep 0.5; shot Virtual-1 music-none; kill $MPD; sleep 1.5
ok "MPD gone: it goes on" "$(o music playState)" "no player"
grep -a 'WARN\|ERROR\|panicked\|CRITICAL\|mpd:\|players' "$LOG" | sort | uniq -c | head; echo "$BAD failed"
