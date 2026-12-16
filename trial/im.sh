# bash trial/im.sh gtk|egui: Japanese through fcitx5 + mozc, with real key presses (ydotool)
. ~/dev/rs/trial/probe.sh
K=$1; export YDOTOOL_SOCKET=/tmp/ydotool.sock
mkdir -p ~/.config/fcitx5; pkill -x fcitx5; sleep 1
cat > ~/.config/fcitx5/profile <<'P'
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
setsid fcitx5 -d >/tmp/fcitx.log 2>&1; sleep 3
begin $K || exit 1
say open 2 full; sleep 1; timeout 3 fcitx5-remote -s mozc; sleep 0.5; echo "im: $(timeout 3 fcitx5-remote -n)"
ydotool key 49:1 49:0 23:1 23:0 35:1 35:0 24:1 24:0 49:1 49:0 22:1 22:0 >/dev/null   # n i h o n n? (nihongo is below)
sleep 0.8; shot $K-im-composing
ydotool key 57:1 57:0 >/dev/null; sleep 0.8; shot $K-im-candidates
ydotool key 28:1 28:0 >/dev/null; sleep 0.6; shot $K-im-done
grep '^action' /tmp/trial.log | tail -3
end; pkill -x fcitx5
