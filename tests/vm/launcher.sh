# bash tests/vm/launcher.sh: the launcher: its field hovered and typed in, apps, maths, the web, symbols, the clipboard. The
# browser and the terminal are stand-ins; qalc, wl-copy and cliphist are real, cliphist with a history of its own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
# The test types with a US keyboard.
set_keyboard_layout() { timeout 5 hyprctl eval "hl.config({input={kb_layout=\"$1\"}})" >/dev/null; sleep 0.3; }
ORIGINAL_LAYOUT=$(hyprctl getoption input:kb_layout -j | python3 -c 'import json, sys; print(json.load(sys.stdin)["str"])'); set_keyboard_layout us
trap 'stop_bar; set_keyboard_layout "$ORIGINAL_LAYOUT"; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
BACKSPACE=14 DELETE=111 PAGEDOWN=109
type_text() { timeout 10 ydotool type --key-delay 25 --key-hold 10 -- "$1" >/dev/null; sleep "${2:-0.5}"; }
take_started_program() { wait_until "cat $TEST_DIR/did 2>/dev/null" "$1"; rm -f "$TEST_DIR/did"; }
wait_for_card() { wait_until "card_state" "$1"; }
saved_value() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2]))' "$(find "$TEST_DIR/state" -name launcher.json)" "$1"; }
mkdir -p "$TEST_DIR/bin" "$TEST_DIR/data/applications"; export PATH=$TEST_DIR/bin:$PATH XDG_DATA_HOME=$TEST_DIR/data CLIPHIST_DB_PATH=$TEST_DIR/clips.db TERMINAL=standin
for program in xdg-open zebra-top standin; do printf '#!/bin/sh\necho "%s $*" >"%s/did"\n' $program "$TEST_DIR" >"$TEST_DIR/bin/$program"; chmod +x "$TEST_DIR/bin/$program"; done
add_app() { printf '[Desktop Entry]\nType=Application\nName=%s\nGenericName=%s\nExec=%s\nTerminal=%s\n%s\n' "$2" "$3" "$4" "$5" "$6" >"$TEST_DIR/data/applications/$1.desktop"; }
add_app zebra "Zebra One" "Striped" "sh -c \"echo zebra >$TEST_DIR/did\" %U" false
add_app zebratwo "Zebra Two" "Striped" "zebra-top %f --all" true
add_app zebrahidden "Zebra Hidden" "" "true" false "NoDisplay=true"
printf 'first words' | cliphist store; printf 'aX9!kd83Lm2q' | cliphist store; printf 'second line\nand more' | cliphist store
python3 - <<'P' | cliphist store
import struct, sys, zlib
png_chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
rows = b"".join(b"\0" + b"\xff\xb0\0" * 320 for _ in range(200))
sys.stdout.buffer.write(b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 320, 200, 8, 2, 0, 0, 0)) + png_chunk(b"IDAT", zlib.compress(rows)) + png_chunk(b"IEND", b""))
P
write_config <<<'{ "bar": { "left": ["clock"], "center": ["launcher"], "right": ["workspaces"] }, "hoverPeek": true }'
record_focus; start_bar; sleep 1; LAUNCHER_X=$(tab_center_x launcher)

echo "== hovered"
move_cursor $LAUNCHER_X 12; expect "resting the mouse on the launcher opens its search field" "$(wait_for_card '"open":"peek"')" '"open":"peek"'; sleep 0.4; screenshot Virtual-1 launcher-peek
type_text zebra; expect "typed in, all of it opens" "$(card_state)" '"open":"full"'; sleep 0.5; screenshot Virtual-1 launcher-apps
press_key $ENTER; expect "Enter starts the first" "$(take_started_program zebra)" zebra; expect "and it closes" "$(wait_for_card '')" ''
expect "the start of the app is counted" "$(wait_until 'saved_value launches' "{'zebra': 1}")" "{'zebra': 1}"
move_cursor 600 600; sleep 0.8; move_cursor $LAUNCHER_X 12; wait_for_card '"open":"peek"' >/dev/null; sleep 0.4; press_key $ENTER; expect "Enter with nothing typed: the one started most" "$(take_started_program zebra)" zebra; expect "and it closes" "$(wait_for_card '')" ''
move_cursor 600 600; sleep 0.8; move_cursor $LAUNCHER_X 12; wait_for_card '"open":"peek"' >/dev/null; sleep 0.4; press_key $ESC; expect "Esc closes the field" "$(card_state)" ""
move_cursor 600 600; sleep 0.8; move_cursor $LAUNCHER_X 12; wait_for_card '"open":"peek"' >/dev/null; move_cursor 600 600; expect "left empty, it closes" "$(wait_for_card '')" ""

echo "== apps"
ostrobar launcher toggle; expect "the command opens it" "$(wait_for_card '"open":"full"')" '"open":"full"'; sleep 0.4
take_announcements >/dev/null; type_text zebra; press_key $DOWN; expect "↓ says the next" "$(take_announcements | grep -o 'Zebra Two, Striped$')" "Zebra Two, Striped"
press_key $ENTER; expect "one for the terminal" "$(take_started_program 'standin -e zebra-top --all')" "standin -e zebra-top --all"
add_app zebranew "Zebra Aaa" "" "sh -c \"echo new >$TEST_DIR/did\"" false
ostrobar launcher toggle; sleep 0.5; type_text "zebra aa"; press_key $ENTER; expect "one installed since" "$(take_started_program new)" new
ostrobar launcher toggle; sleep 0.5; type_text "zebra hid"; press_key $ENTER; expect "a hidden one isn't there: a search" "$(take_started_program 'xdg-open https://duckduckgo.com/?q=zebra%20hid')" 'xdg-open https://duckduckgo.com/?q=zebra%20hid'

echo "== maths and the web"
ostrobar launcher search "6 * 7" ; sleep 1.5; screenshot Virtual-1 launcher-maths; press_key $ENTER; expect "the answer is copied" "$(wait_until 'wl-paste -n' 42)" 42
ostrobar launcher toggle; sleep 0.4; take_announcements >/dev/null; type_text "6*7" 1; type_text "+1" 1; expect "each new answer is said" "$(take_announcements | grep -o '= 4[23]' | paste -sd' ')" "= 42 = 43"; press_key $ESC
ostrobar launcher toggle; sleep 0.4; type_text "svt.se/a"; press_key $ENTER; expect "Enter on a web address opens it" "$(take_started_program 'xdg-open https://svt.se/a')" "xdg-open https://svt.se/a"

echo "== symbols"
ostrobar launcher mode emoji; sleep 2; screenshot Virtual-1 launcher-emoji
take_announcements >/dev/null; type_text "red heart" 0.8; expect "its name is said once" "$(take_announcements | tr ";" "\n" | tail -1)" "red heart"; press_key $ENTER; expect "one by its name" "$(wait_until 'wl-paste -n' '❤️')" '❤️'
expect "a copied emoji is saved among the recent ones" "$(wait_until 'saved_value recent' "['❤️']")" "['❤️']"
ostrobar launcher toggle; sleep 0.5; type_text ":grinning face" 1; screenshot Virtual-1 launcher-colon; press_key $DOWN $RIGHT $LEFT $ENTER; expect "':' goes to emoji, and the arrows among them" "$(wait_until 'wl-paste -n' '😀')" '😀'
ostrobar launcher mode emoji; sleep 0.8; press_key $ENTER; expect "the last copied is first" "$(wait_until 'wl-paste -n' '😀')" '😀'
ostrobar launcher mode symbols; sleep 0.5; press_key $TAB; type_text whatever 0.6; screenshot Virtual-1 launcher-kaomoji; press_key $ENTER; expect "Tab goes to kaomoji" "$(wait_until "wl-paste -n | grep -c '▽'" 1)" 1

echo "== the clipboard"
ostrobar launcher mode clipboard; sleep 1.5; screenshot Virtual-1 launcher-clipboard
expect "its pictures are made" "$(ls "$XDG_RUNTIME_DIR/ostrobar/launcher" | wc -l)" 1
take_announcements >/dev/null; press_key $DOWN $DOWN; expect "a password isn't said, only that there's one" "$(take_announcements | grep -o 'aX9\|hidden: looks like a password')" "hidden: looks like a password"
press_key $ESC; expect "and deleted when it closes" "$(wait_until 'ls "$XDG_RUNTIME_DIR/ostrobar/launcher" 2>/dev/null | wc -l' 0)" 0
ostrobar launcher mode clipboard; sleep 0.8; type_text aX9 0.4; screenshot Virtual-1 launcher-nothing; press_key $ESC
ostrobar launcher mode clipboard; sleep 0.8; type_text "more second"; press_key $ENTER; expect "one copied back" "$(wait_until 'wl-paste -n' $'second line\nand more')" $'second line\nand more'
ostrobar launcher mode clipboard; sleep 0.8; press_key $DOWN $DOWN; press_key $SHIFT+$DELETE; sleep 0.6; expect "Shift+Delete takes one out" "$(cliphist list | grep -c aX9)" 0
expect "and it stays open" "$(card_state)" '"open":"full"'; press_key $ENTER; expect "on the next one" "$(wait_until 'wl-paste -n' 'first words')" 'first words'

echo "== clicks"
click $LAUNCHER_X 12 0xC1; sleep 0.5; expect "the right button: all of it" "$(card_state)" '"open":"full"'; click $LAUNCHER_X 12 0xC1; expect "a right click again closes the launcher" "$(wait_for_card '')" ""
click $LAUNCHER_X 12; sleep 0.6; type_text zebra; click $LAUNCHER_X 190; expect "a click on a row starts its app" "$(take_started_program zebra)" zebra
ostrobar launcher mode nothing >/dev/null; expect "no such tab" "$?" 1
sleep 0.5; expect "nothing's wrong in the log" "$(grep -ac 'WARN\|ERROR\|panicked\|CRITICAL' "$BAR_LOG")" 0; grep -a 'WARN\|ERROR\|panicked\|CRITICAL' "$BAR_LOG" | head -5
echo "$FAILED_COUNT failed"
