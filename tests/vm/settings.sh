# bash tests/vm/settings.sh: ⚙, used as a person would, with the mouse and the keyboard; and what becomes of their config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/giver "$TEST_DIR/config/ostrobar/pills/"
take_config_changes() { diff "$TEST_DIR/was" "$CONFIG" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$CONFIG" "$TEST_DIR/was"; }
cat >"$CONFIG" <<'C'
// mine
{
    "theme": "everforest/dark",     // the one I like
    "look": {
        // rounder than most
        "radius": 8
    },
    "keyboardPeek": false,
    "bar": { "left": ["example", "giver"], "right": ["settings"] }
}
C
cp "$CONFIG" "$TEST_DIR/was"; start_bar; record_focus
SETTINGS_X=$(tab_center_x settings)

echo "== looking"
move_cursor $SETTINGS_X 17; sleep 0.8; screenshot Virtual-1 quick; move_cursor 600 600; sleep 0.8
for page in theme look bar dateTime; do ostrobar settings section $page; sleep 0.7; screenshot Virtual-1 "page-$page"; done; expect "a section there isn't" "$(ostrobar settings section nope)" "ostrobar: which section? theme, editor, look, bar, keys, dateTime, units, privacy, pills, apps, access, captures, automations"
expect "open by a command" "$(card_state)" '"open":"full"'; ostrobar settings close; sleep 0.4; expect "'settings close' closes the settings" "$(card_state)" ""; expect "nothing's written by looking" "$(take_config_changes)" ""

echo "== with the keyboard"
ostrobar bar navTo settings; sleep 0.4; press_key $SPACE; expect "it starts at the section that's shown" "$(focused)" "toggle button: Date and time"; press_key $UP $UP $UP; expect "↑ ↑ ↑" "$(focused)" "toggle button: Layout"; press_key $SPACE; sleep 0.3; expect "chosen, and still on it" "$(focused)" "toggle button: Layout"; screenshot Virtual-1 keyboard
press_key $RIGHT; expect "→ into the page, level with it" "$(focused)" "slider: Corners of cards"; press_key $UP; expect "↑ goes to the slider above" "$(focused)" "slider: Corners of boxes"
press_key $RIGHT $RIGHT; sleep 1; expect "→ → on it: two more, and the comment stays" "$(take_config_changes)" '< "radius": 8 > "radius": 10'; expect "the card's still open" "$(card_state)" '"open":"full"'; expect "and the keyboard on it" "$(focused)" "slider: Corners of boxes"
press_key $TAB; expect "Tab: back to the theme's" "$(focused)" "button: Corners of boxes: Reset"; press_key $SPACE; sleep 0.8; expect "nothing left of one's own" "$(take_config_changes)" '< "look": { < // rounder than most < "radius": 10 < },' ; echo "     and the keyboard is on: $(focused)"
press_key $ESC; sleep 0.4; expect "Esc: back to its section" "$(focused)$(card_state)" 'toggle button: Layout"open":"full"'; press_key $ESC $ESC

echo "== a theme"
ostrobar settings section theme; sleep 0.6; attempts=0; until [ "$(focused)" = "toggle button: Gruvbox, Light" ] || [ $((attempts += 1)) -gt 30 ]; do press_key $TAB; done; expect "found with Tab" "$(focused)" "toggle button: Gruvbox, Light"; press_key $SPACE; sleep 1.2; screenshot Virtual-1 gruvbox
expect "written, and its comment stays" "$(take_config_changes)" '< "theme": "everforest/dark", // the one I like > "theme": "gruvbox/light", // the one I like'; expect "the bar has the theme that was chosen" "$(ostrobar theme get)" gruvbox/light; expect "still open, with the keyboard there" "$(card_state) $(focused)" '"open":"full" toggle button: Gruvbox, Light'
ostrobar theme set nord >/dev/null; sleep 0.6; press_key $SPACE; sleep 1; expect "chosen here, it goes before one set by a command" "$(ostrobar theme get)" gruvbox/light; press_key $ESC

echo "== a slider, dragged"
ostrobar settings section look; sleep 0.7; screenshot Virtual-1 drag-0; move_cursor 849 91; ydotool click 0x40; for i in $(seq 12); do ydotool mousemove -x 8 -y 0; sleep 0.15; done; screenshot Virtual-1 drag-1; expect "nothing's changed while it's held" "$(take_config_changes)" ""; ydotool click 0x80; sleep 1.2; screenshot Virtual-1 drag-2; change=$(take_config_changes); expect "let go, it's written once, as it stands" "$(echo "$change" | grep -c 'look')" 1; echo "     $change"; expect "and the card's still open" "$(card_state)" '"open":"full"'; press_key $ESC; move_cursor 600 600

echo "== the bar"
ostrobar settings section bar; sleep 0.6; attempts=0; until [ "$(focused)" = "toggle button: Language: English" ] || [ $((attempts += 1)) -gt 20 ]; do press_key $TAB; done; echo "     $(tail -14 "$TEST_DIR/focus" | paste -sd';')"; expect "the keyboard reaches the choice of language" "$(focused)" "toggle button: Language: English"
press_key $SPACE; sleep 0.4; screenshot Virtual-1 languages; press_key $UP $UP 28; sleep 1.2; screenshot Virtual-1 other-language; expect "choosing another language is written in the config, and the bar uses it" "$(take_config_changes | grep -o '"language": "[a-z]*"')" "\"language\": \"$(ostrobar lang get)\""; echo "     $(ostrobar lang get)"
press_key $ESC $ESC; grep -c . "$CONFIG" >/dev/null; expect "a pill that hasn't said so can't" "$(ostrobar giver manage | grep -c "hasn't said")" 1
expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$BAR_LOG" | cut -c1-150 | head -5
echo "$FAILED_COUNT failed"
