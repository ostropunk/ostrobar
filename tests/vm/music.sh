# bash tests/vm/music.sh: the playing track, its cards and commands: the real MPD with made-up tracks nobody hears, and another player.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $MPD_PID $MPRIS_PID $PLAYER_PID $RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
export MPD_HOST=127.0.0.1 MPD_PORT=6611
# send_to_mpd COMMAND…: sends a command to MPD and prints the answer
send_to_mpd() { python3 -c 'import socket, sys
connection = socket.create_connection(("127.0.0.1", 6611), 5); stream = connection.makefile("rw"); stream.readline()
for command in sys.argv[1:]:
    stream.write(command + "\n"); stream.flush()
    while not (line := stream.readline().rstrip()).startswith(("OK", "ACK")) and line: print(line)
    if line.startswith("ACK"): print(line)' "$@"; }
# record_states: writes MPD's state to $TEST_DIR/states each time that it starts or stops playing. states_since_click prints those since the file
# was emptied: nothing if a click was lost, and "play pause" or "pause" if it counted twice
record_states() { python3 -c 'import socket
connection = socket.create_connection(("127.0.0.1", 6611)); stream = connection.makefile("rw"); stream.readline()
def answer(command):
    stream.write(command + "\n"); stream.flush()
    return [line.rstrip() for line in iter(stream.readline, "OK\n") if line]
while answer("idle player"):
    print(next(line[7:] for line in answer("status") if line.startswith("state: ")), flush=True)' >>"$TEST_DIR/states" & RECORDER_PID=$!; }
states_since_click() { uniq "$TEST_DIR/states" | paste -sd' '; }
mpd_status() { send_to_mpd status | sed -n "s/^$1: //p"; }
music_tab_point() { tab_value music "round(tab['x'] + $1), round(tab['y'] + tab['height'] / 2)"; }
music_card_state() { tab_value music 'tab["open"]'; }

MUSIC_DIR=$TEST_DIR/music; mkdir -p "$MUSIC_DIR" "$TEST_DIR/mpd/playlists"
for i in $(seq 1 30); do
    title=$(printf 'Track %02d' "$i"); [ "$i" = 2 ] && title="A title that is so long that it never fits on the bar, nor in a card beside its buttons"
    echo "file '$MUSIC_DIR/$i.flac'" >>"$TEST_DIR/all"
    ffmpeg -v error -f lavfi -i "sine=frequency=$((200 + i * 20)):duration=240" -ar 44100 -sample_fmt s16 -metadata title="$title" \
        -metadata artist="Made-up Band" -metadata album="Nothing Real" -metadata date=1999 -metadata track="$i" "$MUSIC_DIR/$(printf %02d "$i").flac" &
    [ $((i % 4)) = 0 ] && wait
done; wait
magick -size 600x600 gradient:'#d08020'-'#204080' -fill white -draw 'circle 300,300 300,180' "$MUSIC_DIR/cover.jpg"
cat >"$TEST_DIR/mpd.conf" <<C
music_directory "$MUSIC_DIR"
playlist_directory "$TEST_DIR/mpd/playlists"
db_file "$TEST_DIR/mpd/db"
state_file "$TEST_DIR/mpd/state"
bind_to_address "127.0.0.1"
port "6611"
audio_output {
    type "null"
    name "nobody"
}
C
mpd --no-daemon "$TEST_DIR/mpd.conf" >"$TEST_DIR/mpd.log" 2>&1 & MPD_PID=$!
[ "$(wait_until 'send_to_mpd stats 2>/dev/null | sed -n "s/^songs: //p"' 30)" = 30 ] || { echo "MPD hasn't the tracks"; cat "$TEST_DIR/mpd.log"; exit 1; }
send_to_mpd 'add "/"' 'save "Evening"' clear 'findadd title "Track 01"' 'save "One"' clear 'load "Evening"' 'play 0' 'pause 1'
mpd-mpris -host 127.0.0.1 -port 6611 >"$TEST_DIR/mpris.log" 2>&1 & MPRIS_PID=$!

write_config <<<'{ "bar": { "left": [{ "player": ["clock", "music"] }] }, "hoverPeek": true }'
start_bar; move_cursor 900 600
[ "$(wait_until 'ostrobar bar pills | grep -c "\"music\""' 1)" = 1 ] || { echo "no music on the bar"; cat "$BAR_LOG"; exit 1; }
echo "== the tab and the commands"
expect "'music playState' says paused at the start" "$(wait_until 'ostrobar music playState' paused)" paused
screenshot Virtual-1 music-paused
expect "playPause says what it's then" "$(ostrobar music playPause)" playing; expect "and it plays" "$(wait_until 'mpd_status state' play)" play
expect "'music setPlaying false' answers paused" "$(ostrobar music setPlaying false)" paused; expect "'music setPlaying false' pauses MPD" "$(wait_until 'mpd_status state' pause)" pause
expect "nothing else than true or false" "$(ostrobar music setPlaying maybe | tail -1)" "ostrobar: true or false"
ostrobar music setPlaying true >/dev/null; wait_until 'mpd_status state' play >/dev/null
ostrobar music next >/dev/null; expect "'music next' goes to the second track" "$(wait_until 'mpd_status song' 1)" 1; sleep 0.5; screenshot Virtual-1 music-long
sleep 4; screenshot Virtual-1 music-long-moved
ostrobar music previous >/dev/null; expect "'music previous' goes back to the first track" "$(wait_until 'mpd_status song' 0)" 0

echo "== the pointer"
PLAY_POINT=$(music_tab_point '9 + 14 + 6 + 5'); TITLE_POINT=$(music_tab_point "tab['width'] - 30")
click $PLAY_POINT; expect "its own part of the tab: paused" "$(wait_until 'mpd_status state' pause)" pause; sleep 0.6; expect "and no card" "$(music_card_state)" None
click $PLAY_POINT; expect "and playing again" "$(wait_until 'mpd_status state' play)" play
move_cursor 900 600; click $TITLE_POINT 0xC2; expect "the middle button" "$(wait_until 'mpd_status state' pause)" pause
move_cursor $TITLE_POINT; expect "resting on it: its card" "$(wait_until music_card_state peek)" peek; sleep 0.6; screenshot Virtual-1 music-peek
expect "the pill knows that it's paused" "$(wait_until 'ostrobar music playState' paused)" paused
record_states; sleep 0.5; : >"$TEST_DIR/states"; timeout 5 ydotool click 0xC2 >/dev/null; expect "the middle button on that too, and only once" "$(wait_until states_since_click play)" play
sleep 0.5; expect "and it goes on playing" "$(states_since_click) $(mpd_status state)" "play play"; kill $RECORDER_PID
move_cursor 900 600; expect "the small card closes when the mouse leaves it" "$(wait_until music_card_state None)" None; sleep 0.5
click $TITLE_POINT; for i in 1 2 3 4; do screenshot Virtual-1 "music-grows-$i"; done
expect "a click: the player" "$(wait_until music_card_state full)" full; sleep 0.8; screenshot Virtual-1 music-full

echo "== its keys"
press_key $SPACE; expect "Space in the player pauses MPD" "$(wait_until 'mpd_status state' pause)" pause
press_key $RIGHT; expect "→: the next track" "$(wait_until 'mpd_status song' 1)" 1; press_key $LEFT; expect "←: the one before" "$(wait_until 'mpd_status song' 0)" 0
press_key $ESC; expect "Esc closes it" "$(wait_until music_card_state None)" None
record_focus; expect "the tab says whether it plays" "$(tab_text music | sed 's/playing\|paused/STATE/')" "button: Music: STATE, Made-up Band, Track 01"
ostrobar music toggle; wait_until music_card_state full >/dev/null; sleep 0.5
tab_to "*Shuffle*"; press_key $SPACE; expect "the Shuffle button turns shuffle on in MPD" "$(wait_until 'mpd_status random' 1)" 1; press_key $SPACE; expect "the Shuffle button turns shuffle off again" "$(wait_until 'mpd_status random' 0)" 0
tab_to "*Repeat*"; press_key $SPACE; expect "the first press on Repeat repeats the queue" "$(wait_until 'mpd_status repeat' 1)" 1; press_key $SPACE; expect "the second press on Repeat repeats one track" "$(wait_until 'mpd_status single' 1)" 1; expect "and it says so" "$(wait_until focused "toggle button: Repeat one track")" "toggle button: Repeat one track"
screenshot Virtual-1 music-repeat-one
press_key $SPACE; expect "the third press on Repeat turns repeat off" "$(wait_until 'echo "$(mpd_status repeat)$(mpd_status single)"' 00)" 00
tab_to "*Position*"; ELAPSED_BEFORE=$(mpd_status elapsed); press_key $RIGHT; expect "→ on its line: 5 s on" "$(wait_until 'python3 -c "print(4 < $(mpd_status elapsed) - $ELAPSED_BEFORE < 7)"' True)" True
tab_to "*Queue"; until focused | grep -q '^group\|^list\|Track'; do press_key $TAB; [ $((QUEUE_ATTEMPTS += 1)) -gt 8 ] && break; done
press_key $DOWN $DOWN $ENTER; expect "the third of the queue" "$(wait_until 'mpd_status song' 2)" 2; sleep 0.4; screenshot Virtual-1 music-queue
tab_to "*Playlists*"; press_key $SPACE; sleep 0.4; screenshot Virtual-1 music-playlists
# The keyboard also stops at the text beside it, so go past that.
for _ in 1 2 3; do press_key $TAB; focused | grep -q "^grouping" && break; done
press_key $DOWN $ENTER; expect "a playlist in its place" "$(wait_until 'mpd_status playlistlength' 1)" 1; expect "the chosen playlist starts playing" "$(wait_until 'mpd_status state' play)" play
sleep 0.4; screenshot Virtual-1 music-one
tab_to "*Queue*"; until [[ "$(focused)" != *Playlists* ]]; do press_key $TAB; done
press_key $ESC; wait_until music_card_state None >/dev/null
send_to_mpd clear 'load "Evening"' 'play 14'; wait_until 'mpd_status song' 14 >/dev/null; ostrobar music toggle; wait_until music_card_state full >/dev/null; sleep 0.8; screenshot Virtual-1 music-middle
# The current track is in the middle of the queue, so the row above it is the previous one.
move_cursor 700 192; timeout 5 ydotool click 0xC0 >/dev/null; expect "a click on a track plays it" "$(wait_until '[ "$(mpd_status song)" != 14 ] && echo other' other)" other
move_cursor 328 386; timeout 5 ydotool click 0xC0 >/dev/null; sleep 0.8; screenshot Virtual-1 music-alone
expect "without the queue, and that's kept" "$(cat "$TEST_DIR"/state/*/pills/music/music.json)" '{"showQueue":false}'
timeout 5 ydotool click 0xC0 >/dev/null; sleep 0.3
ostrobar music toggle; expect "toggle closes it" "$(wait_until music_card_state None)" None

echo "== another player"
python3 "$REPO/tests/vm/mprisapp.py" browser >"$TEST_DIR/app" 2>&1 & PLAYER_PID=$!
send_to_mpd 'pause 1'; wait_until 'wc -l <"$TEST_DIR/app"' 0 >/dev/null; sleep 1
expect "the one that plays" "$(ostrobar music playPause)" paused; expect "the other player is asked to pause" "$(wait_until 'tail -1 "$TEST_DIR/app"' Paused)" Paused
ostrobar music playPause >/dev/null; wait_until 'mpd_status state' play >/dev/null; send_to_mpd 'pause 1'; sleep 0.5
timeout 3 busctl --user call org.mpris.MediaPlayer2.browser /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Play; sleep 0.6
ostrobar music toggle; wait_until music_card_state full >/dev/null; sleep 0.8; screenshot Virtual-1 music-other; ostrobar music toggle
kill $PLAYER_PID; send_to_mpd stop; kill $MPRIS_PID; expect "none at all" "$(wait_until 'ostrobar music playState' 'no player')" "no player"
sleep 0.5; screenshot Virtual-1 music-none; kill $MPD_PID; sleep 1.5
expect "MPD gone: it goes on" "$(ostrobar music playState)" "no player"
finish 'music: mpd: '
