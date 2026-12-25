# bash tests/vm/keys.sh: the bar driven by the keyboard alone, and what a screen reader is told of it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SCREENSHOT_DIR:?}"/*.png
trap 'stop_bar; remove_screen BIG; kill $WINDOW_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,grid} "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/messages RECORDINGS=$REPO/recordings/trial
recorded_pills='{ "a": [{ "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }] }'
bar_rows="\"left\": [\"example\", $recorded_pills], \"right\": [\"grid\", \"simple\"]"
configure_bar() { write_config <<<"{ \"bar\": { $bar_rows }, \"keyboardStart\": \"left\" ${1:+, $1} }"; sleep 1.6; : >"$MESSAGE_LOG"; }
toggle_bar_focus() { timeout 3 "$BIN" bar nav; sleep 0.5; }
expect_focused() { expect "$1" "$(focused)" "$2"; }
take_messages() { grep -v prepare "$MESSAGE_LOG" | sed -E 's/^recorded ([23]) \S+ /\1 /; s/^recorded \S+ /1 /; s/^simple /s /; s/[{}"'"'"']//g; s/(msg|part|event): //g; s/  +/ /g' | paste -sd';'; : >"$MESSAGE_LOG"; }
ESC=1 TAB=15 SHIFT=42 ENTER=28 SPACE=57 LEFT=105 RIGHT=106 UP=103 DOWN=108 F6=64
kitty --class under sh -c "cat >$TEST_DIR/under" >/dev/null 2>&1 & WINDOW_PID=$!
: >"$MESSAGE_LOG"; write_config <<<"{ \"bar\": { $bar_rows }, \"keyboardStart\": \"left\" }"; timeout 3 "$BIN" bar nav; expect "a command with no bar says so" $? 1; "$BIN" bar fly 2>/dev/null; expect "whatever it is" $? 1
start_bar; record_focus

echo "== on the bar"
toggle_bar_focus; expect_focused "it starts at the left" "button: Example"; screenshot Virtual-1 ring
press_key $RIGHT; expect_focused "→ goes from the first pill to the next" "button: List: 3 min"; expect "its card opens for a look" "$(take_messages)" "1 opened, peek, rows: 28"; screenshot Virtual-1 peek
press_key $RIGHT $RIGHT $RIGHT; expect_focused "→ over to the other end" "button: Grid"; press_key $RIGHT; expect_focused "past one that can't be used" "button: Simple"
press_key $RIGHT; expect_focused "→ on the last pill goes round to the first" "button: Example"; press_key $LEFT; expect_focused "← round the other way" "button: Simple"
press_key $TAB $SHIFT+$TAB $SHIFT+$TAB; expect_focused "Tab and Shift+Tab too" "button: Grid"
take_messages >/dev/null; press_key $ESC; sleep 0.3; wtype 'back'; wtype -k Return; sleep 0.3; expect "Esc gives the keyboard back" "$(tail -1 "$TEST_DIR/under")" back
toggle_bar_focus; expect_focused "it starts at the left again" "button: Example"; toggle_bar_focus; wtype 'again'; wtype -k Return; sleep 0.3; expect "the command gives it back too" "$(tail -1 "$TEST_DIR/under")" again
toggle_bar_focus; press_key $ENTER; sleep 0.3; wtype 'clicked'; wtype -k Return; sleep 0.4; expect "Enter on one without a card clicks it, and lets go" "$(tail -1 "$TEST_DIR/under")" clicked

echo "== in a card"
toggle_bar_focus; press_key $RIGHT $DOWN; expect_focused "↓ goes in, where the pill says" "button: Line 1, 3 min"; press_key $DOWN $DOWN; expect_focused "↓ twice goes to the third line" "button: Line 3, 9 min"; screenshot Virtual-1 row
press_key $UP $UP $UP; expect_focused "↑ up to the buttons" "toggle button: All"; press_key $RIGHT; expect_focused "→ goes to the next button in the card (All to Late)" "toggle button: Late"; take_messages >/dev/null; press_key $SPACE; expect "a chip says that it's on" "$(take_messages)" "1 action, action: late, value: true"; press_key $SPACE; press_key $RIGHT; expect_focused "→ goes to the button after that (Late to Refresh)" "button: Refresh"; take_messages >/dev/null; press_key $SPACE; expect "Space uses it" "$(take_messages)" "1 action, action: refresh"
press_key $UP $UP; expect_focused "↑ out to the bar" "button: List: 3 min"; expect "going out of the card to the bar closes it" "$(take_messages)" "1 closed"
press_key $DOWN; for i in $(seq 30); do ydotool key $DOWN:1 $DOWN:0; sleep 0.03; done; sleep 0.4; expect_focused "a long list is scrolled" "button: Line 30, 90 min"; screenshot Virtual-1 scrolled
press_key $ESC; expect_focused "Esc: back on its tab" "button: List: 3 min"
press_key $RIGHT $ENTER; press_key $TAB; echo "     in the drawing: $(focused)"; press_key $TAB $TAB; echo "     and on: $(focused)"; press_key $ESC; take_messages >/dev/null
press_key $RIGHT $ENTER; expect_focused "a text field" "text: Name"; wtype 'a b'; sleep 0.3; expect "a screen reader can read what is written in the field" "$(focused_details --text)" "a b"; expect "Space and letters are typed" "$(take_messages | grep -o 'value: a b')" "value: a b"
press_key $DOWN; expect_focused "↓ to the next" "password text: Password"; PASSWORD=hunter2; wtype "$PASSWORD"; sleep 0.3; password_text=$(focused_details --text); press_key $DOWN $DOWN $DOWN $DOWN; expect_focused "and on to the slider" "slider: Size"; take_messages >/dev/null; press_key $RIGHT $RIGHT; expect "→ moves it" "$(take_messages | grep -o '[^ ]*$')" 42.0
expect "a screen reader gets signs instead of the password" "$([ -n "$password_text" ] && echo signs)" signs; expect_none "and the password is said nowhere" "$PASSWORD" <(echo "$PASSWORD") "$TEST_DIR/focus" <(echo "$password_text"); press_key $ESC $ESC

echo "== a month: one stop, with the arrows in it"
toggle_bar_focus; press_key $LEFT $LEFT $ENTER; take_messages >/dev/null; expect_focused "at the top" "button: Before"; press_key $DOWN; expect_focused "↓ into it, where it stands" "button: day 10"
press_key $RIGHT; expect_focused "→ a day" "button: day 11"; press_key $DOWN; expect_focused "↓ a week" "button: day 18"; press_key $SPACE; sleep 0.3; expect_focused "chosen, and still there" "button: day 18"; expect "the pill knows" "$(take_messages)" "action day:18"; screenshot Virtual-1 month
press_key $TAB; expect_focused "Tab goes past the rest of it" "button: Event 1, 12:00"; press_key $SHIFT+$TAB; expect_focused "and back to the day it stands on" "button: day 18"
press_key $DOWN $DOWN; expect_focused "↓ out of it, to the text under it" "label: A note in a frame, long enough to go on over several lines of the card so it's seen that it does."
ydotool key 20:1 20:0; ydotool key 42:1 50:1 50:0 42:0; ydotool key 45:1 45:0; sleep 0.4; expect "its own keys" "$(take_messages)" "key grid.today;key grid.more"; press_key $ESC $ESC

echo "== a card the mouse opened"
click 130 17; sleep 0.4; press_key $DOWN; expect_focused "the arrows go on in it" "button: Line 2, 6 min"; press_key $UP $UP $UP; press_key $UP; expect_focused "and out onto the bar" "button: List: 3 min"; press_key $ESC; move_cursor 600 600; sleep 0.5
click 130 17; sleep 0.4; toggle_bar_focus; press_key $ESC; expect_focused "the command goes into the one that's open" "button: List: 3 min"; press_key $ESC; take_messages >/dev/null

echo "== the settings, and your keys"
move_cursor 600 600
configure_bar '"keyboardPeek": false, "keyboardVim": true'; toggle_bar_focus; press_key 38; expect_focused "l goes to the next pill with keyboardVim" "button: List: 3 min"; expect "no card by itself" "$(take_messages)" ""; screenshot Virtual-1 no-peek; press_key 36 36; expect_focused "j goes into the card and down with keyboardVim" "button: Line 2, 6 min"; press_key $ESC $ESC
echo '{ "bar": { "bar.right": ["n"],
"bar.left": ["Left"], "bar.use": ["Space"], "bar.back": ["q"], "bar.next": ["n"] } }' >"$TEST_DIR/config/ostrobar/keys.json"; sleep 1.5
toggle_bar_focus; press_key 49; expect_focused "keys of your own, followed as they change" "button: List: 3 min"; press_key 16; sleep 0.2; wtype 'mine'; wtype -k Return; sleep 0.3; expect "to leave with too" "$(tail -1 "$TEST_DIR/under")" mine
expect "what's wrong in them is said" "$(grep -c 'is used for both bar.right and bar.next' "$BAR_LOG")" 1; rm "$TEST_DIR/config/ostrobar/keys.json"; configure_bar '"keyboardStart": "grid"'

echo "== more bars"
write_config <<<"{ \"keyboardStart\": \"left\", \"keyboardPeek\": false, \"bar\": { \"top\": { \"left\": [\"example\"] }, \"bottom\": { \"left\": [\"simple\"] }, \"side\": { \"left\": { \"top\": [\"grid\", $recorded_pills] } } } }"; sleep 1.8
toggle_bar_focus; expect_focused "the top one first" "button: Example: Example 1"; press_key $F6; expect_focused "F6: the left one" "button: Grid"; press_key $DOWN; expect_focused "↓ goes along it" "button: List: 3 min"; press_key $RIGHT; expect_focused "→ into the screen" "button: Line 1, 3 min"; press_key $LEFT; expect_focused "← and back" "button: List: 3 min"
press_key $F6; expect_focused "F6: the bottom one" "button: Simple"; press_key $UP; echo "     ↑ into it: $(focused)"; press_key $ESC $F6; expect_focused "F6 on the last bar goes round to the first" "button: Example: Example 1"; press_key $SHIFT+$F6; expect_focused "Shift+F6 goes to the bar before, round from the first to the last" "button: Simple"; press_key $ESC
add_screen BIG 2560x1440@60 1280x0; write_config <<<'{ "keyboardStart": "left", "bar": { "left": ["example"] }, "monitors": { "BIG": { "left": ["simple"] } } }'; sleep 1.8; move_cursor 2000 900; sleep 0.3; toggle_bar_focus; expect_focused "the bar on the screen you're on" "button: Simple"; press_key $ESC

expect_none "every stop has a name" "no name" "$REPO/tests/vm/record_focus.py" "$TEST_DIR/focus"
finish 'is used for both bar\.right and bar\.next'
