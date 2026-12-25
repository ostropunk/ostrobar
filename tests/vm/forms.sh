# bash tests/vm/forms.sh: ⚙'s Automations page, and the wallpaper, the pointer and the fonts: with the keyboard, and what's written.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/walls"; WALLPAPER_DIR=$(cd "$TEST_DIR/walls" && pwd -P); python3 "$REPO/tests/vm/pictures.py" "$WALLPAPER_DIR"
mkdir -p "$TEST_DIR/data/icons/Zebra/cursors"; export XDG_DATA_HOME=$TEST_DIR/data
cat >"$CONFIG" <<'C'
// mine
{
    "theme": "nord/dark",
    "bar": { "left": ["clock"], "right": ["settings"] }
}
C
start_bar; record_focus; TAB_LIMIT=90
# replace_text TEXT: replaces what is in the field that the keyboard is in
replace_text() { press_key $ENTER 29+30; timeout 5 wtype -- "$1"; press_key $ENTER; sleep 0.5; }
automations_setting() { config_value automations; }

echo "== the first automation"
ostrobar settings section automations; sleep 0.8; expect "nothing's written by looking" "$(automations_setting)" null
tab_to "button: Add an automation"; press_key $SPACE; sleep 0.8
expect "adding an automation writes one with the usual values" "$(automations_setting)" '[{"from": "sunset", "to": "sunrise", "variant": "dark"}]'; screenshot Virtual-1 automation
tab_to "toggle button: When: *"; expect "its time, in words" "$(focused)" "toggle button: When: When it's dark"
tab_to "toggle button: Starts: *"; press_key $SPACE $UP $ENTER; sleep 0.6; expect "before, and not how long: nothing's written" "$(automations_setting)" '[{"from": "sunset", "to": "sunrise", "variant": "dark"}]'
tab_to "*Starts: how long before*"; replace_text 0:45; expect "how long before" "$(automations_setting)" '[{"from": "sunset-00:45", "to": "sunrise", "variant": "dark"}]'
replace_text soon; expect "not a time: as it was" "$(automations_setting)" '[{"from": "sunset-00:45", "to": "sunrise", "variant": "dark"}]'; screenshot Virtual-1 wrong
tab_to "toggle button: Repeats: *"; press_key $SPACE $DOWN $ENTER; sleep 0.6
expect "every week: today" "$(automations_setting | grep -o '"repeat".*')" "\"repeat\": {\"every\": \"week\", \"days\": [\"$(LC_ALL=C date +%a | tr A-Z a-z)\"]}}]"
tab_to "toggle button: rain"; press_key $SPACE; sleep 0.5; expect "in the rain" "$(automations_setting | grep -o '"weather": [^,}]*')" '"weather": "rain"'
tab_to "*Temperature: below"; replace_text -3; expect "a temperature limit of -3 is written in the config" "$(automations_setting | grep -o '"temperature": {[^}]*}')" '"temperature": {"below": -3}'
tab_to "*: Night light"; press_key $SPACE; sleep 0.5; expect "a warm screen" "$(automations_setting | grep -o '"nightLight": [0-9]*')" '"nightLight": 3500'
tab_to "*: Start"; press_key $SPACE; sleep 0.5; expect "a command: nothing yet" "$(automations_setting | grep -c launch)" 0; screenshot Virtual-1 filled
tab_to "text: Start"; replace_text true; expect "and now there is" "$(automations_setting | grep -o '"launch": "[^"]*"')" '"launch": "true"'
expect "the keyboard's still in the field" "$(focused)" "text: Start"; expect "the rest of the file is as it was" "$(head -1 "$CONFIG"; config_value theme)" $'// mine\n"nord/dark"'

echo "== more than one"
tab_to "button: Add an automation"; press_key $SPACE; sleep 0.8
tab_to "button: Move automation 2 up"; press_key $SPACE; sleep 0.8; expect "the second goes first" "$(automations_setting | python3 -c 'import json, sys; print([len(automation) for automation in json.load(sys.stdin)][0])')" 3
tab_to "button: Remove automation 1"; press_key $SPACE; sleep 0.8; tab_to "button: Remove automation 1"; press_key $SPACE; sleep 0.8; expect "none left: nothing in the file" "$(automations_setting) $(grep -c automations "$CONFIG")" "null 0"

echo "== the wallpaper"
ostrobar settings section theme; sleep 0.8; shown_wallpaper() { readlink "$TEST_DIR/state/ostrobar/theme/wallpaper"; }
tab_to "text: Wallpaper"; replace_text "$WALLPAPER_DIR/nord.png"; sleep 2; expect "for the theme that's worn" "$(config_value wallpaper)" "{\"pictures\": {\"nord/dark\": \"$WALLPAPER_DIR/nord.png\"}}"
expect "and it's the one" "$(shown_wallpaper)" "$WALLPAPER_DIR/nord.png"; screenshot Virtual-1 wallpaper
tab_to "button: Wallpaper: Restore default"; press_key $SPACE; sleep 1; expect "the theme's again" "$(config_value wallpaper)" null

echo "== the pointer"
tab_to "*: Cursor"; press_key $SPACE; sleep 1; expect "follows the theme" "$(config_value themeApps)" '{"cursor": true}'
tab_to "toggle button: Cursor: *"; press_key $SPACE; sleep 0.4; screenshot Virtual-1 pointers; choose_zebra_cursor() { attempts=0; until [ "$(config_value cursorTheme)" = '"Zebra"' ] || [ $((attempts += 1)) -gt 8 ]; do press_key $DOWN $ENTER; sleep 0.5; press_key $SPACE; done; }; choose_zebra_cursor
press_key $ESC; expect "an installed one" "$(config_value cursorTheme)" '"Zebra"'
ostrobar settings section theme; sleep 0.6; tab_to "button: Cursor: Restore default"; press_key $SPACE; sleep 0.8; expect "restoring the cursor removes it from the config" "$(config_value cursorTheme)" null
tab_to "toggle button: Contrast: *"; press_key $SPACE $DOWN $ENTER; sleep 0.8; expect "choosing readable contrast is written in the config" "$(config_value contrast)" '"readable"'; press_key $SPACE $UP $ENTER; sleep 0.8; expect "as the theme has it" "$(config_value contrast)" null

echo "== the apps' fonts"
ostrobar settings section look; sleep 0.8; LAST_FONT=$(fc-list --format '%{family[0]}\n' | sort -u | tail -1); echo "     $(fc-list --format '%{family[0]}\n' | sort -u | wc -l) of them, the last is $LAST_FONT"
tab_to "toggle button: Apps: *"; press_key $SPACE; sleep 0.4; timeout 5 wtype -- "${LAST_FONT:1}"; sleep 0.5; screenshot Virtual-1 fonts; press_key $DOWN $ENTER; sleep 0.8; expect "some of its name is enough" "$(config_value fonts)" "{\"desktop\": \"$LAST_FONT\"}"
press_key $ESC $ESC

expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$BAR_LOG" | cut -c1-150 | head -5
echo "$FAILED_COUNT failed"
