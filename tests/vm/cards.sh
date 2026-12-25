# bash tests/vm/cards.sh: cards and panels: opening, pinning, closing, what's in them used, on every edge and screen.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; remove_screen BIG; kill $WINDOW_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,badPill} "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/heard RECORDINGS=$REPO/recordings/trial
recorded_pills='{ "a": [{ "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }] }'
bar_rows="\"left\": [\"example\", $recorded_pills], \"right\": [\"simple\"]"
LIST_X=130; DRAWING_X=220; FIELDS_X=300; AWAY_POINT="900 700"
configure_cards() { write_config <<<"{ \"bar\": { $bar_rows }, \"reduceMotion\": ${1:-false} ${2:+, $2} }"; sleep ${3:-1.6}; clear_messages; }
clear_messages() { : >"$MESSAGE_LOG"; }
messages() { sed -E 's/^(recorded[ 0-9]*|simple) ([A-Za-z]+-?[0-9]* )?/\1 /' "$MESSAGE_LOG" | grep -v prepare | sed -E 's/recorded /1 /; s/^(1 )?([23]) /\2 /; s/[{}"'"'"']//g; s/(msg|part): //g; s/, rows: [0-9]+//g; s/  +/ /g' | paste -sd';'; }
expect_messages() { expect "$1" "$(messages)" "$2"; clear_messages; }
ESC=1; TAB=15; ENTER=28; SPACE=57; RIGHT=106; DOWN=108
compare_shots() { [ "$(magick "$SHOTS/$1.png" -crop "$3" +repage rgb:- | md5sum)" = "$(magick "$SHOTS/$2.png" -crop "$3" +repage rgb:- | md5sum)" ] && echo same || echo other; }

kitty --class under sh -c "cat >$TEST_DIR/under" >/dev/null 2>&1 & WINDOW_PID=$!
: >"$MESSAGE_LOG"; write_config <<<"{ \"bar\": { $bar_rows } }"; start_bar; move_cursor $AWAY_POINT; sleep 1.5; clear_messages; screenshot Virtual-1 closed

echo "== hovering"
hyprctl dispatch "hl.dsp.cursor.move({x = $LIST_X, y = 17})" >/dev/null; ydotool mousemove -x 1 -y 0; ydotool mousemove -x 0 -y 500; move_cursor $AWAY_POINT; sleep 0.8; expect_messages "passing by opens nothing" ""
move_cursor $LIST_X 17; sleep 0.6; screenshot Virtual-1 peek; expect_messages "resting the mouse on a tab opens its small card" "1 opened, peek"
move_cursor $LIST_X 110; sleep 0.8; expect_messages "it stays with the pointer on it" ""
move_cursor $AWAY_POINT; sleep 0.15; move_cursor $LIST_X 110; sleep 0.8; expect_messages "and through a slip outside" ""
move_cursor $DRAWING_X 17; sleep 0.5; expect_messages "another tab takes over" "1 closed;2 opened, peek"
move_cursor $AWAY_POINT; sleep 1; expect_messages "leaving a small card closes it" "2 closed"; screenshot Virtual-1 left; expect "and all is as before" "$(compare_shots closed left 1280x34+0+0)" same

echo "== pinning"
click $LIST_X 17; sleep 0.5; expect_messages "a click pins" "1 opened, peek;1 opened, full" ; move_cursor $AWAY_POINT; sleep 0.8; expect_messages "leaving it doesn't close it" ""
move_cursor $DRAWING_X 17; sleep 0.6; expect_messages "nor does hovering another" ""; screenshot Virtual-1 pinned
click $DRAWING_X 17; sleep 0.5; expect_messages "a click on another goes to that" "1 closed;2 opened, full"
click $DRAWING_X 17; sleep 0.8; expect_messages "one on its own tab closes it" "2 closed, byTab: true"
click $DRAWING_X 17; sleep 0.8; expect_messages "and one more opens it: no hover first" "2 opened, full"
click $DRAWING_X 350; sleep 0.8; expect_messages "its empty space is as its tab" "2 closed, byTab: true"
move_cursor $AWAY_POINT; click $LIST_X 17; sleep 0.5; clear_messages; press_key $ESC; expect_messages "Esc closes" "1 closed"
move_cursor $AWAY_POINT; sleep 0.3; click $LIST_X 17; sleep 0.5; clear_messages; click 900 300; sleep 0.8; expect_messages "a click elsewhere closes" "1 closed"
wtype 'under'; wtype -k Return; sleep 0.4; expect "and the window there has the keyboard" "$(tail -1 "$TEST_DIR/under")" under
move_cursor $LIST_X 17; sleep 0.6; move_cursor $((LIST_X + 600)) 100; sleep 0.1; clear_messages; click $((LIST_X + 600)) 100; wtype 'beside'; wtype -k Return; sleep 0.4; expect "beside a card it clicks through" "$(tail -1 "$TEST_DIR/under")" beside; move_cursor $AWAY_POINT; sleep 0.8; clear_messages

echo "== what's in it, used"
click $FIELDS_X 17; sleep 0.6; screenshot Virtual-1 fresh; clear_messages; wtype 'Anna'; wtype -k Return; sleep 0.3; expect_messages "the first field has the keyboard" "3 action, action: userTyped, value: A;3 action, action: userTyped, value: An;3 action, action: userTyped, value: Ann;3 action, action: userTyped, value: Anna;3 action, action: user, value: Anna"
press_key $TAB; wtype 'hunter2'; wtype -k Return; sleep 0.3; expect_messages "what's typed in a password field is sent to the pill as a secret" "3 action, action: password, value: (a secret, 7 long)"; screenshot Virtual-1 typed
expect "is in no log" "$(grep -c hunter2 "$BAR_LOG")" 0
expect "and gone from the field" "$(compare_shots fresh typed 380x12+180+146)" same
press_key $TAB; wtype -M ctrl a -m ctrl; wtype '6.15'; wtype -k Return; sleep 0.3; expect_messages "a time typed in a time field is sent as minutes" "3 action, action: at, value: 375.0"
press_key $TAB $SPACE $DOWN $ENTER; sleep 0.4; expect_messages "a drop-down, with the keyboard" "3 action, action: server, value: b"
press_key $TAB $SPACE; expect_messages "Space on a switch sends its new value" "3 action, action: keep, value: false"
KEY_PAUSE=0.08 press_key $TAB $RIGHT $RIGHT $RIGHT; sleep 0.4; expect_messages "a slider tells where it stops, once" "3 action, action: size, value: 43.0"
press_key $TAB $SPACE; expect_messages "Space on a button sends its action" "3 action, action: signIn"; screenshot Virtual-1 used
press_key $TAB $TAB; wtype "B"; sleep 0.3; expect_messages "and Tab goes round in the card, past its heading" "3 action, action: userTyped, value: B"; wtype -M ctrl a -m ctrl; wtype "Anna"; for _ in 1 2; do ydotool key 42:1 15:1 15:0 42:0; sleep 0.2; done
ydotool key 42:1 15:1 15:0 42:0; sleep 0.3; click $FIELDS_X 17 0xC2; sleep 0.6; screenshot Virtual-1 changed; clear_messages; press_key $RIGHT; sleep 0.4; expect_messages "the pill moves the slider, and the keyboard is still on it" "3 action, action: size, value: 61.0"
expect "what was typed is still there" "$(compare_shots used changed 300x22+120+64)" same
ostrobar recorded turn "recorded 3" >/dev/null; sleep 0.5; press_key $RIGHT; sleep 0.4; expect_messages "the parts change places, and the keyboard goes along" "3 action, action: size, value: 61.0"
press_key $ESC; move_cursor $AWAY_POINT; sleep 0.8; clear_messages
click $LIST_X 17; sleep 0.6; click $LIST_X 17 0xC2; sleep 0.8; screenshot Virtual-1 shorter; expect "a row that changed" "$(compare_shots pinned shorter 100x20+600+84)" other; press_key $ESC; move_cursor $AWAY_POINT; sleep 0.8; clear_messages

echo "== the simple form"
click 1230 17; sleep 0.6; expect_messages "it's told once that it opened" "simple event: open"; screenshot Virtual-1 simple
press_key $TAB $SPACE; sleep 0.2; clear_messages; press_key $ESC; move_cursor $AWAY_POINT; sleep 0.5; clear_messages
move_cursor 1230 17; sleep 0.6; click 1140 73; sleep 0.4; expect_messages "a slider used on a hovered card" "simple event: open;simple event: action, action: much, value: 20"; move_cursor $AWAY_POINT; sleep 0.8; screenshot Virtual-1 simple-pinned; expect "using a slider on a hovered card pins the card" "$(compare_shots simple-pinned closed 200x60+1060+50)" other; press_key $ESC; clear_messages

echo "== settings"
configure_cards false '"hoverPeek": false'; move_cursor $LIST_X 17; sleep 0.6; expect_messages "with hoverPeek false, resting the mouse opens nothing" ""; click $LIST_X 17; sleep 0.4; expect_messages "but a click" "1 opened, full"; press_key $ESC
move_cursor $AWAY_POINT; configure_cards false '"cardTimes": { "opens": 1500, "closes": 50 }'; move_cursor $LIST_X 17; sleep 0.8; expect_messages "your own times: not yet" ""; sleep 1.2; expect_messages "the card opens after the time that the user has set" "1 opened, peek"; move_cursor $AWAY_POINT; sleep 0.5; screenshot Virtual-1 timed
configure_cards true; move_cursor $AWAY_POINT; click $DRAWING_X 17; sleep 0.12; screenshot Virtual-1 still; sleep 0.5; screenshot Virtual-1 stiller; expect "with no motion it's there at once" "$(compare_shots still stiller 700x400+0+60)" same; press_key $ESC; move_cursor $AWAY_POINT; sleep 0.6

echo "== the bar's own"
write_config <<<'{ "language": "sv", "bar": { "left": ["nopill", { "badPill": { "do": "crash" } }] } }'; sleep 18; screenshot Virtual-1 own-closed
click 25 17; sleep 0.6; screenshot Virtual-1 stopped; starts_before=$(grep -c 'badPill: started' "$BAR_LOG"); press_key $SPACE; sleep 1; expect "a stopped pill's button starts it" "$(($(grep -c 'badPill: started' "$BAR_LOG") > starts_before))" 1; press_key $ESC; move_cursor $AWAY_POINT; sleep 0.5
move_cursor 1250 17; sleep 0.7; screenshot Virtual-1 problems; move_cursor $AWAY_POINT; sleep 0.5

echo "== every edge, and two screens"
for edge in bottom left right; do
    case $edge in bottom) edge_bar="\"bottom\": { $bar_rows }"; tab_point="40 783";; left) edge_bar="\"side\": { \"left\": { \"top\": [$recorded_pills], \"bottom\": [\"simple\"] } }"; tab_point="17 30";; right) edge_bar="\"side\": { \"right\": { \"top\": [$recorded_pills], \"bottom\": [\"simple\"] } }"; tab_point="1263 30";; esac
    [ $edge = bottom ] && tab_point="$LIST_X 783"
    write_config <<<"{ \"bar\": { $edge_bar } }"; sleep 1.8; move_cursor 600 400; clear_messages; click $tab_point; sleep 0.6; screenshot Virtual-1 "$edge"; # On a side bar, the tab folds out first, and the card opens from there or with a click.
    expect_messages "a click on a tab opens its card (bar at the $edge)" "$([ $edge = bottom ] && echo '1 opened, peek;')1 opened, full"; press_key $ESC; move_cursor 600 400; sleep 0.6; clear_messages
done
add_screen BIG 2560x1440@60 1280x0 1.6; configure_cards; FIRST_SCREEN_X=$(hyprctl monitors -j | python3 -c "import json, sys; print(next(monitor['x'] for monitor in json.load(sys.stdin) if monitor['name'] == 'Virtual-1'))")
click $((FIRST_SCREEN_X + LIST_X)) 17; sleep 0.5; expect_messages "a click opens a card on the first of two screens" "1 opened, peek;1 opened, full"; screenshot Virtual-1 here; click $((1280 + DRAWING_X)) 17; sleep 0.8; expect_messages "a card on the other screen closes this one" "1 closed;2 opened, full"
screenshot BIG big; screenshot Virtual-1 not-here; expect "here it's closed" "$(compare_shots closed not-here 1280x34+0+0)" same; press_key $ESC; move_cursor $AWAY_POINT; sleep 0.6; clear_messages
click $((1280 + LIST_X)) 17; sleep 0.5; expect_messages "and one there" "1 opened, peek;1 opened, full"; remove_screen BIG; sleep 1; expect "a screen gone with a card open" "$(kill -0 $BAR_PID && layer_count)" 1

echo "== again and again"
memory_before=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$BAR_PID/smaps_rollup)
for i in $(seq 25); do click $LIST_X 17; click $DRAWING_X 17; click $FIELDS_X 17; ydotool key 1:1 1:0; done; move_cursor $AWAY_POINT; sleep 1
memory_after=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$BAR_PID/smaps_rollup); expect "75 openings: its memory is level ($memory_before → $memory_after MB)" "$((memory_after < memory_before + 12))" 1
ticks_before=$(awk '{print $14+$15}' /proc/$BAR_PID/stat); sleep 4; ticks_after=$(awk '{print $14+$15}' /proc/$BAR_PID/stat); expect "and nothing goes on (CPU over 4 s)" "$((ticks_after - ticks_before))" 0
awk '/^Pss:/{printf "the bar: PSS %.0f MB\n", $2/1024}' /proc/$BAR_PID/smaps_rollup
expect "no pill crashed but the one that should" "$(grep "ended (" "$BAR_LOG" | grep -vc badPill)" 0; grep -B3 "recorded: ended" "$BAR_LOG"
grep -E "WARNING|CRITICAL|panick|^error" "$BAR_LOG" | sort | uniq -c
echo "$FAILED_COUNT failed"
