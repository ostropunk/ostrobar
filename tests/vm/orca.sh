# bash tests/vm/orca.sh: what Orca says as the bar is driven by the keyboard. Read it: it's for ears, not for a count.
. "$(dirname "$0")/probe.sh"; trap 'stop_bar; pkill -x orca; rm -rf "${TEST_DIR:?}"' EXIT
command -v orca >/dev/null || { echo "Orca isn't installed"; exit 1; }
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,grid} "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/messages RECORDINGS=$REPO/recordings/trial
write_config <<<'{ "keyboardStart": "left", "keyboardPeek": false, "bar": { "left": ["example", { "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }, "grid", "simple", "nopill"] } }'
start_bar; move_cursor 600 600; pkill -x orca; sleep 0.5; setsid orca --debug-file "$TEST_DIR/orca" >/dev/null 2>&1 & sleep 7
print_new_speech() { sleep "${1:-0.9}"; grep -E "SPEECH OUTPUT" "$TEST_DIR/orca" | tail -n +$((SPEECH_COUNT + 1)) | sed -E "s/^.*SPEECH OUTPUT: //; s/^/      /"; SPEECH_COUNT=$(grep -cE "SPEECH OUTPUT" "$TEST_DIR/orca"); }
SPEECH_COUNT=$(grep -cE "SPEECH OUTPUT" "$TEST_DIR/orca")
press_and_read() { echo "$1"; shift; for code in "$@"; do ydotool key $code:1 $code:0; sleep 0.1; done; print_new_speech; }
echo "Super+B"; "$BIN" bar toggleKeyboard; print_new_speech
press_and_read "→ the list" 106; press_and_read "↓ into it" 108; press_and_read "↓" 108; press_and_read "↑ ↑ the buttons" 103 103; press_and_read "→" 106; press_and_read "Esc" 1
press_and_read "→ the drawing" 106; press_and_read "↓ into it" 108; press_and_read "↓" 108; press_and_read "Esc" 1
press_and_read "→ the fields" 106; press_and_read "↓ into it" 108; echo "typing"; wtype 'ab'; print_new_speech; press_and_read "↓ the password" 108; wtype 's3cr3t'; print_new_speech; press_and_read "↓ the time" 108; press_and_read "↓ the drop-down" 108; press_and_read "↓ the switch" 108; press_and_read "Space" 57; press_and_read "↓ the slider" 108; press_and_read "→" 106; press_and_read "Esc" 1
press_and_read "→ the month" 106; press_and_read "↓ into it" 108; press_and_read "↓ a day" 108; press_and_read "→" 106; press_and_read "↓ ↓ the note" 108 108 108; press_and_read "Esc" 1
press_and_read "→ the simple one" 106; press_and_read "↓ into it" 108; press_and_read "Esc" 1; press_and_read "→ what's wrong" 106; press_and_read "↓ into it" 108; press_and_read "Esc Esc" 1 1
echo "the password in what's said: $(grep SPEECH "$TEST_DIR/orca" | grep -c s3cr3t)"
