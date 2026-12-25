# bash tests/vm/config.sh: the config changed while a card is open, and changed by the pills, with everything else in it as it was.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,giver} "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/messages RECORDINGS=$REPO/recordings/trial; : >"$MESSAGE_LOG"
fields_pill='{ "recorded": { "play": "fields" } }'
typed_value() { tail -1 "$MESSAGE_LOG" | grep -o '"value": .*' | tr -d '}'; }
write_config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [$fields_pill, \"giver\"] } }"; start_bar; move_cursor 600 600
record_focus

echo "== a card that's open"
click 40 17; sleep 0.6; wtype An; sleep 0.3; screenshot Virtual-1 before
write_config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields_pill], \"right\": [\"clock\"] } }"; sleep 1.5; screenshot Virtual-1 moved
expect "it stays, though its pill has moved" "$(card_state)" '"open":"full"'; wtype na; sleep 0.3; expect "what's typed goes on" "$(typed_value)" '"value": "Anna"'
write_config <<<"{ \"theme\": \"gruvbox/light\", \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields_pill], \"right\": [\"clock\"] } }"; sleep 1.5; screenshot Virtual-1 light
expect "in another theme too" "$(card_state)" '"open":"full"'; ydotool key 107:1 107:0; wtype B; sleep 0.3; expect "with the keyboard where it was, and what's typed" "$(typed_value)" '"value": "AnnaB"'
card_event_count() { grep -c '"opened"\|"closed"' "$MESSAGE_LOG"; }; expect "the pill was told when its card opened" "$(card_event_count | sed 's/^[1-9].*/yes/')" yes; : >"$MESSAGE_LOG"; ostrobar theme set nord >/dev/null; sleep 0.5; expect "by a command as well" "$(card_state)" '"open":"full"'; expect "and the pill isn't told of any of it" "$(card_event_count)" 0
write_config <<<'{ "keyboardPeek": false, "bar": { "left": ["example", "giver"] } }'; sleep 1.5; expect "its pill gone, so is the card" "$(card_state)" ""; wtype x; expect "and the other pills are still there" "$(pills_on_bar)" "example giver"
write_config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields_pill] } }"; sleep 1.5; ostrobar bar toggleKeyboard; sleep 0.4
write_config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [$fields_pill, \"example\", \"giver\"] } }"; sleep 1.5; expect "the keyboard stays on its pill" "$(tail -1 "$TEST_DIR/focus")" "button: Fields: Sign in"; ydotool key 106:1 106:0; sleep 0.4; expect "and goes on from there" "$(tail -1 "$TEST_DIR/focus")" "button: Example"; ydotool key 1:1 1:0

echo "== a pill keeps its settings"
rm "$CONFIG"; mkdir "$TEST_DIR/dotfiles"; cat >"$TEST_DIR/dotfiles/config.json" <<'C'
// mine: do not touch
{
    "theme": "nord/dark",   // for now
    "bar": {
        "left": [
            "example",
            // two of these
            { "giver": { "word": "one", "hiddenByCards": false } },
            { "box": [{ "giver": {
                // a comment of its own
                "word": "two"
            } }, "clock"] }
        ],
        "right": ["giver"],     // and one without
    },
}
C
chmod 640 "$TEST_DIR/dotfiles/config.json"; ln -s "$TEST_DIR/dotfiles/config.json" "$CONFIG"; cp "$TEST_DIR/dotfiles/config.json" "$TEST_DIR/config-before"; sleep 1.6
take_config_changes() { diff "$TEST_DIR/config-before" "$TEST_DIR/dotfiles/config.json" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$TEST_DIR/dotfiles/config.json" "$TEST_DIR/config-before"; }
expect "the pill has an instance with settings for each of its three entries" "$(ostrobar giver words)" '{"giver": "one", "giver 2": "two", "giver 3": "none"}'
ostrobar giver set "giver 2" word '"TWO"' >/dev/null; sleep 0.8; expect "only its own entry" "$(take_config_changes)" '< "word": "two" > "word": "TWO"'; expect "and it's told" "$(ostrobar giver words)" '{"giver": "one", "giver 2": "TWO", "giver 3": "none"}'
ostrobar giver set "giver 3" word '"three"' >/dev/null; sleep 0.8; expect "one without any" "$(take_config_changes)" '< "right": ["giver"], // and one without > "right": [{ "giver": { "word": "three" } }], // and one without'
ostrobar giver set giver word null >/dev/null; sleep 0.8; expect "back to its default" "$(take_config_changes)" '< { "giver": { "word": "one", "hiddenByCards": false } }, > { "giver": { "hiddenByCards": false } },'
expect "the link is a link, and nobody else may read it" "$([ -L "$CONFIG" ] && stat -c %a "$TEST_DIR/dotfiles/config.json")" 640; expect "nothing's left beside it" "$(ls "$TEST_DIR/dotfiles")" config.json
ostrobar giver set giver nope 1 >/dev/null; ostrobar giver set "giver 9" word 1 >/dev/null; sleep 0.6; expect "a setting it doesn't have, an instance there isn't" "$(take_config_changes)$(grep -c "can't be kept" "$BAR_LOG")" 2
sed 's/nord/gruvbox/' "$TEST_DIR/config-before" >"$TEST_DIR/dotfiles/config.json"; ostrobar giver set "giver 2" word '"later"' >/dev/null; sleep 1; expect "what's just been written by hand isn't lost" "$(grep -c 'gruvbox/dark\|"later"' "$TEST_DIR/dotfiles/config.json")" 2
echo '{ "bar": ' >"$TEST_DIR/dotfiles/config.json"; sleep 0.1; ostrobar giver set "giver 2" word '"x"' >/dev/null; sleep 0.8; expect "a broken file is left alone" "$(cat "$TEST_DIR/dotfiles/config.json")" '{ "bar": '
rm "$CONFIG"; usual_pills() { local pills; pills=$(pills_on_bar); [ -n "$pills" ] && ! grep -q giver <<<"$pills" && echo yes; }; expect "without a config, the bar has its usual pills" "$(wait_until usual_pills yes)" yes
# Without a config the calendar is on the bar, and khal has no settings here.
finish 'calendar: critical: Cannot find a config file' 'giver: "(nope|word)" can.t be kept' 'Your settings can.t be read'
