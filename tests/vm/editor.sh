# bash tests/vm/editor.sh: ⚙'s theme editor, with the keyboard and the pointer. (hyprpicker is a stand-in.)
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/bin"; export PATH=$TEST_DIR/bin:$PATH
cat >"$TEST_DIR/bin/hyprpicker" <<P
#!/bin/sh
"$BIN" bar pills >"$TEST_DIR/while"; grim -o Virtual-1 "$SHOTS/picking.png"; echo "#B16286"
P
chmod +x "$TEST_DIR/bin/hyprpicker"
write_config <<<'{ "theme": "nord/dark", "bar": { "right": ["settings"] } }'
start_bar; record_focus; TAB_LIMIT=90
THEMES_DIR=$TEST_DIR/config/ostrobar/themes
# The colour of the box on the bar, which is "bg" in the theme
bar_color() { timeout 5 grim -g "1246,24 1x1" -t ppm - | tail -c3 | od -An -tx1 | tr -d ' \n'; }
# Like the one in probe.sh, but continues as soon as the keyboard has moved, because this page is long
tab_to() { attempts=0; until [[ "$(focused)" == $1 ]] || [ $((attempts += 1)) -gt $TAB_LIMIT ]; do
        lines_before=$(wc -l <"$TEST_DIR/focus"); ydotool key $TAB:1 $TAB:0; checks=0
        until [ "$(wc -l <"$TEST_DIR/focus")" != "$lines_before" ] || [ $((checks += 1)) -gt 25 ]; do sleep 0.02; done; sleep 0.08; done
    [[ "$(focused)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(focused)"; FAILED_COUNT=$((FAILED_COUNT + 1)); }; }
# theme_value FILE KEY…: prints a value from FILE
theme_value() { python3 - "$@" <<'P'
import json, re, sys
try: value = json.loads(re.sub(r"^\s*//.*$", "", open(sys.argv[1]).read(), flags=re.M))
except OSError: value = {}
for key in sys.argv[2:]: value = (value or {}).get(key)
print(value if isinstance(value, str) else json.dumps(value))
P
}
# expect_changed TITLE VALUE OLD: checks that there is a value, and that it isn't OLD
expect_changed() { [ -n "$2" ] && [ "$2" != null ] && [ "$2" != "$3" ] && echo "ok   $1" || { echo "FAIL $1: \"$2\", and it was \"$3\""; FAILED_COUNT=$((FAILED_COUNT + 1)); }; }
open_editor() { ostrobar settings section editor >/dev/null; sleep 1.2; }
replace_text() { press_key $ENTER 29+30; ydotool type -d 30 "$1" >/dev/null; press_key $ENTER; sleep 0.5; }
KITTY_FILE=$TEST_DIR/state/ostrobar/theme/kitty.conf

echo "== a colour moved, and cancelled"
color_before=$(bar_color); open_editor; screenshot Virtual-1 editor
expect "opening it changes nothing" "$(bar_color) $(config_value theme)" "$color_before \"nord/dark\""
tab_to "slider: Hue*"; KEY_PAUSE=0.04 press_key $(for _ in $(seq 70); do echo $RIGHT; done); sleep 1
expect_changed "the bar wears it at once" "$(bar_color)" "$color_before"; expect "the keyboard is still on it" "$(focused | cut -c1-11)" "slider: Hue"
expect "moving a colour writes nothing yet" "$(config_value theme) $(ls "$THEMES_DIR" 2>/dev/null)" '"nord/dark" '; screenshot Virtual-1 moved
tab_to "button: Cancel"; press_key $SPACE; sleep 1; expect "Cancel brings back the old colour, and the config is as before" "$(bar_color) $(config_value theme)" "$color_before \"nord/dark\""

echo "== kept without a name"
tab_to "slider: Hue*"; KEY_PAUSE=0.04 press_key $(for _ in $(seq 70); do echo $RIGHT; done); sleep 0.8; color_during=$(bar_color)
ostrobar settings close; sleep 2; expect "closing the settings keeps the changed colour" "$(bar_color) $(config_value theme)" "$color_during \"current/dark\""
expect "with how it was made" "$(theme_value "$THEMES_DIR/current/dark.json" made harmony) $(theme_value "$THEMES_DIR/current/dark.json" name)" "complementary Current"
expect "the same colour" "$(theme_value "$THEMES_DIR/current/dark.json" colors bg)" "#$color_during"

echo "== a colour by hand"
open_editor; tab_to "button: Error"; press_key $SPACE; tab_to "text: Error"; replace_text "#ff00ff"; tab_to "button: Error: Choose automatically"
screenshot Virtual-1 by_hand; tab_to "button: Error: Colour picker"; press_key $SPACE; sleep 0.5; screenshot Virtual-1 picker
tab_to "*: Error: Colour picker: *"; focused_before=$(focused); echo "     $focused_before"; take_announcements >/dev/null
press_key $LEFT $LEFT $LEFT; announcement=$(take_announcements); echo "     $announcement"; expect_changed "the arrows move it, and it's said" "$announcement" ""
press_key $TAB; echo "     $(focused)"; expect "then the hues" "$(focused | grep -c 'Error: Hue: ')" 1; press_key $DOWN $DOWN
tab_to "button: Error: Set"; expect "not kept yet" "$(theme_value "$THEMES_DIR/current/dark.json" made pins)" null; press_key $SPACE; sleep 0.8
expect "set: the keyboard is back on its square" "$(focused)" "button: Error: Colour picker"
tab_to "button: Done"; press_key $SPACE; sleep 1.5; pinned_color=$(theme_value "$THEMES_DIR/current/dark.json" made pins error)
expect_changed "kept, as it was moved" "$pinned_color" "#ff00ff"; expect "it's the theme's" "$(theme_value "$THEMES_DIR/current/dark.json" colors error)" "$pinned_color"
tab_to "button: Error, chosen by you"; press_key $SPACE; tab_to "button: Error: Choose automatically"; press_key $SPACE; sleep 0.6
tab_to "button: Done"; press_key $SPACE; sleep 1.5; expect "worked out again" "$(theme_value "$THEMES_DIR/current/dark.json" made pins)" null

echo "== with the pointer"
tab_to "button: Error"; press_key $SPACE; tab_to "button: Error: Colour picker"; press_key $SPACE; sleep 0.8; tab_to "*: Error: Colour picker: *"; screenshot Virtual-1 drag_before
# Find the colour square by its colours: a row that goes from white to a hue
square_position() { grim -o Virtual-1 -t ppm - | python3 -c '
import sys
kind, size, max_value, pixels = sys.stdin.buffer.read().split(b"\n", 3); width, height = map(int, size.split())
pixel = lambda x, y: pixels[(y * width + x) * 3:(y * width + x) * 3 + 3]
def ramp(x, y):  # from white to a hue, without a jump
    left, right = pixel(x, y), pixel(x + 160, y)
    return min(left) > 240 and max(right) - min(right) > 180 and all(abs(pixel(x + i, y)[channel] - pixel(x + i + 4, y)[channel]) < 14 for i in range(0, 160, 4) for channel in range(3))
print(*next(((x, y) for y in range(60, height - 180) for x in range(466, width - 170, 2) if ramp(x, y)), (0, 0)))
'; }
# Wait until the page has stopped moving.
attempts=0; until [ "$(square_position)" = "${last_position:=$(square_position)}" ] && [ "$last_position" != "0 0" ] || [ $((attempts += 1)) -gt 10 ]; do last_position=; sleep 0.2; done
read -r SQUARE_X SQUARE_Y < <(square_position); echo "     the square is at $SQUARE_X $SQUARE_Y"
if [ "$SQUARE_X" != 0 ]; then
    focused_before=$(focused); move_cursor $((SQUARE_X + 30)) $((SQUARE_Y + 30)); ydotool click 0x40 >/dev/null; sleep 0.3
    for _ in $(seq 12); do ydotool mousemove -x 8 -y 6 >/dev/null; sleep 0.05; done; screenshot Virtual-1 dragging; SQUARE_Y_DRAGGED=$(square_position | cut -d' ' -f2); expect "the page stays where it is" "$SQUARE_Y_DRAGGED" "$SQUARE_Y"
    ydotool click 0x80 >/dev/null; sleep 1; screenshot Virtual-1 dragged; expect "let go, too" "$(square_position | cut -d' ' -f2)" "$SQUARE_Y"
    expect "the card is open" "$(card_state)" '"open":"full"'; tab_to "button: Error: Set"; press_key $SPACE; tab_to "button: Done"; press_key $SPACE; sleep 1.5
    expect_changed "dragging the pin saves its new position" "$(theme_value "$THEMES_DIR/current/dark.json" made pins)" null
else echo "FAIL the square isn't found"; FAILED_COUNT=$((FAILED_COUNT + 1)); fi

echo "== from the screen"
tab_to "button: Colour: Pick a colour from the screen"; press_key $SPACE; sleep 3
expect "the card was out of the way" "$(grep -c '"open":"full"' "$TEST_DIR/while")" 0; expect "and is back" "$(card_state)" '"open":"full"'
expect "the keyboard too" "$(focused)" "button: Colour: Pick a colour from the screen"; screenshot Virtual-1 picked
tab_to "button: Done"; press_key $SPACE; sleep 1.5; expect "it's made from that" "$(theme_value "$THEMES_DIR/current/dark.json" made base)" "#b16286"

echo "== by a name"
tab_to "*: Variant: *"; press_key $SPACE; sleep 0.5; press_key $DOWN $ENTER; sleep 1; screenshot Virtual-1 light
tab_to "*: Matching colours"; press_key $SPACE; sleep 0.5
tab_to "text: Name"; press_key $ENTER; ydotool type -d 30 "Nord" >/dev/null; sleep 0.5; press_key $TAB; expect "now it can be saved" "$(focused)" "button: Save as a new theme"
press_key $SPACE; sleep 1; screenshot Virtual-1 refused; expect "not one of the bar's" "$(config_value theme) $(ls "$THEMES_DIR" | paste -sd' ')" '"current/dark" current'
tab_to "text: Name"; press_key $ENTER 29+30; ydotool type -d 30 "Night sea" >/dev/null; press_key $TAB; press_key $SPACE; sleep 2; screenshot Virtual-1 saved
expect "saved, and on" "$(config_value theme) $(ostrobar theme get)" '"night-sea/light" night-sea/light'
THEME_FILE=$THEMES_DIR/night-sea/light.json; expect "as it was made" "$(theme_value "$THEME_FILE" name) $(theme_value "$THEME_FILE" made base) $(theme_value "$THEME_FILE" made set)" "Night sea #b16286 true"
sleep 2; expect "the apps have it" "$(grep -ic "$(theme_value "$THEME_FILE" colors bg)" "$KITTY_FILE" | sed 's/[1-9][0-9]*/yes/')" yes
ostrobar settings close; sleep 1; expect "nothing more is kept" "$(config_value theme)" '"night-sea/light"'

expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't|isn't kept" "$BAR_LOG" | cut -c1-150 | head -5
echo "$FAILED_COUNT failed"
