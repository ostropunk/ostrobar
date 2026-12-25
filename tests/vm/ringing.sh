# Helpers for the tests of alarms and timers. Use them after probe.sh. They replace the programs that make sounds and show notifications, and
# write down what those are told: $TEST_DIR/notifications, $TEST_DIR/played and $TEST_DIR/music, where the last is what players are told. `answer_notification again|stop` answers the last notification.
: "${TEST_DIR:?loaded by the tests that ring, after probe.sh: not a test of its own}"
PLAYER_PIDS=; ORIGINAL_PATH=$PATH; mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/played"; : >"$TEST_DIR/music"
cat >"$TEST_DIR/bin/notify-send" <<N
#!/bin/sh
case "\$*" in *" -A "*) has_actions=1 ;; esac
while [ "\$1" != -- ]; do shift; done; shift; echo "\$*" >>"$TEST_DIR/notifications"; echo 4000000000
[ "\$has_actions" ] || exit 0
echo \$\$ >"$TEST_DIR/last-notification-pid"; attempts=0
while [ "\$(cat "$TEST_DIR/last-notification-pid")" = \$\$ ] && [ \$((attempts += 1)) -lt 900 ]; do
    [ -s "$TEST_DIR/chosen-button" ] && { cat "$TEST_DIR/chosen-button"; rm "$TEST_DIR/chosen-button"; exit 0; }
    sleep 0.1
done
sleep 5
N
printf '#!/bin/sh\necho on >>"%s/played"; trap "echo off >>%s/played; exit" TERM; sleep 2 & wait\n' "$TEST_DIR" "$TEST_DIR" >"$TEST_DIR/bin/pw-play"; chmod +x "$TEST_DIR"/bin/*
use_stand_ins() { export PATH=$TEST_DIR/bin:$ORIGINAL_PATH; }
answer_notification() { echo "$1" >"$TEST_DIR/chosen-button"; sleep 0.8; }
start_players() { for player in "one Playing" "two Paused" "playerctld Playing"; do python3 "$REPO/tests/vm/player.py" $player "$TEST_DIR/music" & PLAYER_PIDS="$PLAYER_PIDS $!"; done; }
active_units() { systemctl --user list-units --all --plain --no-legend 'ostrobar-*' | awk '$1 ~ /timer$/ && $4 == "waiting" || $1 ~ /service$/ && $3 != "inactive" { print $1, $4 }' | sed 's/-[0-9]*-[0-9a-f]*\././' | paste -sd';'; }
stop_units() { systemctl --user stop 'ostrobar-timer-*' 'ostrobar-alarm-*' 2>/dev/null; }
sound_state() { pgrep -fc "$TEST_DIR/bin/pw-play" | sed 's/[1-9]/on/'; }
take_lines() { paste -sd';' "$1"; : >"$1"; }
