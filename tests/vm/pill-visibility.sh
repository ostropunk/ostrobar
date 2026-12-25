# bash tests/vm/pill-visibility.sh: a pill is told when nobody can see it: the user is away, or there's no room for it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; remove_screen small; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=/dev/null VISIBILITY_LOG=$TEST_DIR/visibility; : >"$VISIBILITY_LOG"
expect_visibility_told() { expect "$1" "$(paste -sd' ' "$VISIBILITY_LOG")" "$2"; : >"$VISIBILITY_LOG"; }
bar_config='"bar": { "left": ["clock", "example", "giver", "taker"] }, "giveWay": ["hide taker"]'

echo "== away"
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0.05 }"; move_cursor 600 600; start_bar; expect_visibility_told "at its start" True
sleep 3; expect_visibility_told "no input for 3 s" False
move_cursor 610 600; sleep 0.5; expect_visibility_told "the pill is told that it's seen again when the mouse moves" True
sleep 4; expect_visibility_told "the pill is told again after 4 s without input" False
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 1.5; expect_visibility_told "never away: back at once" True; sleep 4; expect_visibility_told "and not again" ""

echo "== no room"
add_screen small 200x600 3000x0
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0, \"monitors\": { \"Virtual-1\": false } }"; sleep 2; screenshot small seen-narrow; expect_visibility_told "hidden on the only bar" False
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 2; expect_visibility_told "there's room on another" True
finish
