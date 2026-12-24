# bash tests/vm/im.sh: Japanese typed in a card through an input method (fcitx5 with mozc), with real keys.
. "$(dirname "$0")/probe.sh"; trap 'stop_bar; pkill -x fcitx5; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills" "$TEST_DIR/config/fcitx5"; cp -r "$(dirname "$0")/recorded" "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/heard RECORDINGS=$REPO/recordings/trial
cat >"$TEST_DIR/config/fcitx5/profile" <<'P'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=mozc

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=mozc
Layout=

[GroupOrder]
0=Default
P
pkill -x fcitx5; sleep 1; setsid fcitx5 -d >/dev/null 2>&1; sleep 3
write_config <<<'{ "keyboardStart": "left", "bar": { "left": [{ "recorded": { "play": "fields" } }] } }'; start_bar; move_cursor 600 600
"$BIN" bar nav; sleep 0.4; ydotool key 28:1 28:0; sleep 0.8; timeout 3 fcitx5-remote -s mozc; sleep 0.5
for key_code in 49 23 35 24 49 34 24; do ydotool key $key_code:1 $key_code:0; sleep 0.05; done      # nihongo
sleep 0.8; screenshot Virtual-1 im-typing; ydotool key 57:1 57:0; sleep 0.8; screenshot Virtual-1 im-choice; ydotool key 28:1 28:0; sleep 0.5; ydotool key 28:1 28:0; sleep 0.5
expect "what the pill got" "$(grep -o '"user", "value": ".*"' "$MESSAGE_LOG" | tail -1 | python3 -c 'import sys; print(sys.stdin.read().strip().encode().decode("unicode_escape"))')" '"user", "value": "日本語"'
echo "$FAILED_COUNT failed"
