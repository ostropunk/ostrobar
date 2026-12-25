# bash tests/vm/pills.sh: ⚙'s page with the pills' own settings, with the keyboard; and what becomes of the config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
TAB_LIMIT=90
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/sky "$TEST_DIR/config/ostrobar/pills/"
replace_text() { ydotool key 29:1 30:1 30:0 29:0; press_key "$@" 28; sleep 1; }
take_config_changes() { diff "$TEST_DIR/was" "$CONFIG" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$CONFIG" "$TEST_DIR/was"; }
cat >"$CONFIG" <<'C'
{
    "bar": {
        "left": ["example", "sky"],     // mine
        "right": [{ "sky": { "warnAt": 70, "yields": true } }, "settings"]
    }
}
C
cp "$CONFIG" "$TEST_DIR/was"; start_bar; record_focus

ostrobar settings section pills; sleep 0.8; screenshot Virtual-1 pills
tab_to "button: Sky"; press_key $SPACE; sleep 0.5; screenshot Virtual-1 sky
tab_to "*Source: *"; expect "the one that doesn't apply isn't there" "$(grep -c contact "$TEST_DIR/focus")" 0
press_key $SPACE $DOWN 28; sleep 1; expect "the chosen source is written in the first Sky's settings" "$(take_config_changes)" '< "left": ["example", "sky"], // mine > "left": ["example", { "sky": { "provider": "metno" } }], // mine'; screenshot Virtual-1 metno
tab_to "*contact*"; replace_text 45; expect "a text setting is written in the config" "$(take_config_changes | grep -o '> .*')" '> "left": ["example", { "sky": { "provider": "metno", "contact": "x" } }], // mine'
tab_to "*Warn at*"; replace_text 48; expect "write a number: nothing's written" "$(take_config_changes)" ""; press_key $TAB; ydotool key 42:1 15:1 15:0 42:0; sleep 0.4; expect "and it's said, on coming back to it" "$(focused)" "text: Warn at (%): write a number"; screenshot Virtual-1 wrong
replace_text 10 6; expect "a number, and the pill has it" "$(take_config_changes | grep -o '"warnAt": 95')" '"warnAt": 95'; screenshot Virtual-1 number
tab_to "*mounts*"; replace_text 30 51 48; expect "a list setting is written as a list" "$(take_config_changes | grep -o '"mounts": \[[^]]*\]')" '"mounts": ["a", "b"]'
tab_to "*dots*"; press_key $SPACE; sleep 0.8; expect "on and off" "$(take_config_changes | grep -o '"dots": [a-z]*')" '"dots": false'
press_key $SPACE; sleep 0.8; expect "and back, it's gone from the config" "$(take_config_changes | grep -o '> .*' | grep -c dots)" 0
ostrobar settings section pills; tab_to "*Source: *"; press_key $SPACE $UP 28; sleep 1; expect "another source takes what went with it along" "$(take_config_changes | grep -o '> .*')" '> "left": ["example", { "sky": { "warnAt": 95, "mounts": ["a", "b"] } }], // mine'
ostrobar settings section pills; tab_to "*Extra*"; press_key $SPACE; sleep 1; expect "an extra that's turned on is written in the config" "$(take_config_changes | grep -o '"extras".*')" '"extras": { "sky.now": true },'
tab_to "*Opens as*"; press_key $SPACE $DOWN $DOWN 28; sleep 1; expect "as a panel" "$(take_config_changes | grep -o '"opensAs": "[a-z]*"')" '"opensAs": "panel"'; screenshot Virtual-1 last
expect "the other Sky is as it was" "$(grep -c '"right": \[{ "sky": { "warnAt": 70, "yields": true } }, "settings"\]' "$CONFIG")" 1
expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -E "CRITICAL|panick|^error|didn't|ERROR" "$BAR_LOG" | cut -c1-200 | head -5
echo "$FAILED_COUNT failed"
