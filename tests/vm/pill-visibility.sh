# bash tests/vm/pill-visibility.sh: a pill is told when there's no room for it, and when the user is away. What is shown goes on meanwhile.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; remove_screen small; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=/dev/null VISIBILITY_LOG=$TEST_DIR/visibility; : >"$VISIBILITY_LOG"
expect_visibility_told() { expect "$1" "$(paste -sd';' "$VISIBILITY_LOG")" "$2"; : >"$VISIBILITY_LOG"; }
bar_config='"bar": { "left": ["clock", "example", "giver", "taker"] }, "giveWay": ["hide taker"]'

echo "== away"
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0.05 }"; move_cursor 600 600; start_bar; expect_visibility_told "at its start" shown
sleep 3; expect_visibility_told "no input for 3 s" "shown, away"
move_cursor 610 600; sleep 0.5; expect_visibility_told "the pill is told that the user is back when the mouse moves" shown
sleep 4; expect_visibility_told "the pill is told again after 4 s without input" "shown, away"
clock_picture() { timeout 5 grim -g "$(tab_value clock '"%d,%d %dx%d" % tuple(round(tab[key]) for key in ("x", "y", "width", "height"))')" -t ppm - | md5sum; }
ostrobar clock timer start 10 >/dev/null; sleep 1; before=$(clock_picture); sleep 2.2; after=$(clock_picture); expect "the countdown goes on while the user is away" "$([ -n "$before" ] && [ "$before" != "$after" ] && echo yes)" yes
expect_visibility_told "and the user is still away" ""; ostrobar clock timer reset >/dev/null
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 1.5; expect_visibility_told "never away: back at once" shown; sleep 4; expect_visibility_told "and not again" ""

echo "== no room"
add_screen small 200x600 3000x0
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0, \"monitors\": { \"Virtual-1\": false } }"; sleep 2; screenshot small seen-narrow; expect_visibility_told "hidden on the only bar" hidden
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 2; expect_visibility_told "there's room on another" shown
finish
