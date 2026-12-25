# bash tests/vm/pill-visibility.sh: a pill is told when there's no room for it, when the screen is off, and when the user is away. What is shown goes on while the user is away.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'set_screen_power on; stop_bar; remove_screen small; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=/dev/null VISIBILITY_LOG=$TEST_DIR/visibility; : >"$VISIBILITY_LOG"
expect_visibility_told() { expect "$1" "$(paste -sd';' "$VISIBILITY_LOG")" "$2"; : >"$VISIBILITY_LOG"; }
# set_screen_power on|off [SCREEN]: every screen, if none is named. screens_on prints the names of those that are on
set_screen_power() { timeout 5 hyprctl dispatch "hl.dsp.dpms({ action = \"$1\"${2:+, monitor = \"$2\"} })" >/dev/null; }
screens_on() { timeout 5 hyprctl monitors -j | python3 -c 'import json, sys; print(*sorted(monitor["name"] for monitor in json.load(sys.stdin) if monitor["dpmsStatus"]))'; }
bar_config='"bar": { "left": ["clock", "example", "giver", "taker"] }, "giveWay": ["move taker"]'

echo "== away"
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0.05 }"; move_cursor 600 600; start_bar; expect_visibility_told "at its start" shown
sleep 3; expect_visibility_told "no input for 3 s" "shown, away"
move_cursor 610 600; sleep 0.5; expect_visibility_told "the pill is told that the user is back when the mouse moves" shown
sleep 4; expect_visibility_told "the pill is told again after 4 s without input" "shown, away"
clock_picture() { timeout 5 grim -g "$(tab_value clock '"%d,%d %dx%d" % tuple(round(tab[key]) for key in ("x", "y", "width", "height"))')" -t ppm - | md5sum; }
ostrobar clock timer start 10 >/dev/null; sleep 1; before=$(clock_picture); sleep 2.2; after=$(clock_picture); expect "the countdown goes on while the user is away" "$([ -n "$before" ] && [ "$before" != "$after" ] && echo yes)" yes
expect_visibility_told "and the user is still away" ""; ostrobar clock timer reset >/dev/null
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 1.5; expect_visibility_told "never away: back at once" shown; sleep 4; expect_visibility_told "and not again" ""

echo "== the screen is off"
ostrobar clock timer start 10 >/dev/null; sleep 1; before=$(clock_picture); set_screen_power off; sleep 1; expect "the screen is off" "$(screens_on)" ""
expect_visibility_told "a pill on a screen that is off is hidden" hidden; sleep 3; expect_visibility_told "and isn't told again" ""
set_screen_power on; sleep 0.3; after=$(clock_picture); expect "the screen is on" "$(screens_on)" Virtual-1; expect_visibility_told "it is shown when the screen comes on" shown
expect "the countdown is right at once" "$([ -n "$before" ] && [ "$before" != "$after" ] && echo yes)" yes; ostrobar clock timer reset >/dev/null
set_screen_power off; sleep 1; expect_visibility_told "off again" hidden; ostrobar bar focusPill clock >/dev/null; press_key $TAB; expect "the screen is still off" "$(screens_on)" ""; expect_visibility_told "a screen counts as on when its bar is used" shown
set_screen_power on; sleep 0.5; press_key $ESC; expect_visibility_told "and nothing more is told when it comes on" ""

echo "== no room"
add_screen small 200x600 3000x0
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0, \"monitors\": { \"Virtual-1\": false } }"; sleep 2; screenshot small seen-narrow; expect_visibility_told "hidden on the only bar" hidden
write_config <<<"{ $bar_config, \"awayAfterMinutes\": 0 }"; sleep 2; expect_visibility_told "there's room on another" shown

echo "== one of two screens is off"
set_screen_power off small; sleep 1; expect "only the small screen is off" "$(screens_on)" Virtual-1; expect_visibility_told "off where there's no room anyway" ""
set_screen_power on small; set_screen_power off Virtual-1; sleep 1; expect "only the large screen is off" "$(screens_on)" small; expect_visibility_told "off on the only screen with room" hidden
set_screen_power on Virtual-1; sleep 0.5; expect_visibility_told "on again" shown
finish
