# bash tests/vm/im.sh: Japanese typed in a card through an input method (fcitx5 with mozc), with real keys.
. "$(dirname "$0")/probe.sh"; trap 'end; pkill -x fcitx5; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills" "$T/config/fcitx5"; cp -r "$(dirname "$0")/recorded" "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial
cat >"$T/config/fcitx5/profile" <<'P'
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
config <<<'{ "keyboardStart": "left", "bar": { "left": [{ "recorded": { "play": "fields" } }] } }'; begin; point 600 600
"$BIN" bar nav; sleep 0.4; ydotool key 28:1 28:0; sleep 0.8; timeout 3 fcitx5-remote -s mozc; sleep 0.5
for k in 49 23 35 24 49 34 24; do ydotool key $k:1 $k:0; sleep 0.05; done      # nihongo
sleep 0.8; shot Virtual-1 im-typing; ydotool key 57:1 57:0; sleep 0.8; shot Virtual-1 im-choice; ydotool key 28:1 28:0; sleep 0.5; ydotool key 28:1 28:0; sleep 0.5
ok "what the pill got" "$(grep -o '"user", "value": ".*"' "$HEARD" | tail -1 | python3 -c 'import sys; print(sys.stdin.read().strip().encode().decode("unicode_escape"))')" '"user", "value": "日本語"'
echo "$BAD failed"
