# bash tests/vm/mistakes.sh: mistakes in the pills' settings, made by hand; and the buttons on ⚠ that correct them.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
config_problems() { ostrobar config problems | sed 's/ (.*config.json\(:[0-9]*\)\?)$/ @\1/'; }
problem_count() { ostrobar config problems | grep -c 'config.json'; }
tab_to_and_count() { local attempts=0; until focused | grep -qF "$1" || [ $((attempts += 1)) -gt 25 ]; do press_key $TAB; done; focused | grep -cF "$1"; }
# press_fix NAME: presses the button with that name on ⚠'s card
press_fix() { ostrobar bar focusPill configCheck >/dev/null; sleep 0.4; press_key $SPACE; sleep 0.6; tab_to_and_count "$1"; screenshot Virtual-1 "mistakes-$2"; press_key $SPACE; sleep 1.2; [ "$2" = settings ] || press_key $ESC $ESC; }
write_config <<'C'
{
    // mine
    "bar": {
        "left": [
            { "button": { "id": "lamp", "on": "true",
                // asks it
                "chek": "true" } }, // the lamp
            { "button": { "id": "lamp", "on": "false" } },
            { "button": { "id": "odd", "off": "true" } }
        ],
        "right": ["settings"]
    },
    "clock": { "sideText": true }
}
C
record_focus; start_bar; sleep 1.5; screenshot Virtual-1 mistakes
cp "$CONFIG" "$TEST_DIR/config-before"; expect "the four mistakes in the config are found" "$(wait_until problem_count 4)" 4; config_problems | sed 's/^/     /'
expect "each with something to do" "$(ostrobar bar focusPill configCheck >/dev/null; sleep 0.4; press_key $SPACE; sleep 0.6; tab_to_and_count 'Change it in the settings'; screenshot Virtual-1 mistakes-first; press_key $ESC $ESC)" 1
expect "nothing's written by itself" "$(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" same
expect "the misspelled one" "$(press_fix 'Change it to "check"' rename) $(grep -c '"check": "true" } }, // the lamp' "$CONFIG") $(wait_until problem_count 3)" "1 1 3"
expect "the id that's there twice" "$(press_fix 'Give it "id": "1"' id) $(grep -c '"id": "1", "on": "false"' "$CONFIG") $(wait_until problem_count 2)" "1 1 2"
expect "the one beside the bar" "$(press_fix 'Put it on the bar' place) $(wait_until problem_count 1) $(is_on_bar clock)" "1 1 1"; expect_none "and is no longer beside it" '^    "clock"' "$TEST_DIR/config-before" "$CONFIG"
expect "the comments stay" "$(grep -c '// mine\|// the lamp\|// asks it' "$CONFIG")" 3
expect "what the pill says" "$(config_problems | grep -c 'odd has a command for turning off, but none for turning on')" 1
expect "'Change it in the settings' opens the settings" "$(press_fix 'Change it in the settings' settings) $(card_state)" '1 "open":"full"'; screenshot Virtual-1 mistakes-page; ostrobar settings close >/dev/null
sed -i 's/"id": "odd", "off": "true"/"id": "odd", "on": "mv ~ \/nowhere", "off": "true"/' "$CONFIG"; sleep 2; expect "one that's too dangerous" "$(config_problems | grep -c 'too dangerous.*mv ~ /nowhere')" 1
sed -i 's/mv ~ \/nowhere/true/' "$CONFIG"; expect "all is well" "$(wait_until problem_count 0)" 0; sleep 0.5; screenshot Virtual-1 mistakes-none
finish 'button has no setting called "chek"' 'button: odd has a command for turning off, but none for turning on' 'button: odd: this command is too dangerous' 'button: more than one has "id"' 'settings for "clock" are in the wrong place'
