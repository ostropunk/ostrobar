# bash tests/vm/chosen.sh: captures that show only the apps that the user has chosen. The real plugin is loaded into the VM's Hyprland. It has to be
# built in ~/dev/capture (CAPTURE=…): it is a repository of its own, ostrobar-capture, with a test of its own for windows, menus and layers that move.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
PLUGIN_FILE=${CAPTURE:-$HOME/dev/capture}/ostrobar-capture.so; [ -e "$PLUGIN_FILE" ] || { echo "no $PLUGIN_FILE"; exit 1; }
. "$(dirname "$0")/magenta_window.sh"
at_end 'run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; restore_hyprland'
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null
bar_config='"bar": { "left": ["clock"], "right": ["capture", "settings"] }, "theme": "nord/dark", "language": "en"'
bar_picture() { grim -g "0,0 1280x40" -t ppm - | md5sum; }
draws_always() { run_hyprctl -j getoption plugin:ostrobar_capture:draw_always | grep -cE '"(bool|int)": *(true|1)'; }
problem_count() { ostrobar config problems | grep -c "the capture plugin isn't running"; }

echo "== without the plugin"
write_config <<<"{ $bar_config }"; move_cursor 900 600; picture_without_bar=$(bar_picture); start_bar; record_focus; TAB_LIMIT=60
expect "the bar is in captures" "$([ "$(bar_picture)" = "$picture_without_bar" ] && echo missing || echo there)" there
ostrobar settings section captures; sleep 1.5; screenshot Virtual-1 chosen-not-offered; expect "the list isn't offered" "$(is_on_screen 'Show only the apps I choose')" no; press_key $ESC $ESC
write_config <<<"{ $bar_config, \"captures\": { \"onlyChosenApps\": true, \"chosenApps\": [\"ostrobar.test.chosen\"] } }"
expect_soon "somebody who turns it on in the config is told that the plugin is missing" problem_count 1
expect_unseen "and what isn't chosen is hidden all the same" "$(watch_while 'open_and_close other')"

echo "== the plugin is loaded"
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; expect_soon "the bar notices it" problem_count 0; expect_soon "and has the plugin draw everything anew" draws_always 1
expect "Hyprland has nothing to complain about" "$(run_hyprctl configerrors | tr -d '[:space:]')" ""
expect_unseen "a window that isn't chosen isn't in a single picture when it opens or closes" "$(watch_while 'open_and_close other')"
open_window chosen; expect_seen "a chosen one is" "$(watch_while 'sleep 1.5')"; screenshot Virtual-1 chosen-app-is-shown; close_window
move_cursor 900 600; expect_soon "the bar isn't in captures, and the wallpaper is seen instead" bar_picture "$picture_without_bar"
load_bar_files; open_window other
expect_unseen "nor when Hyprland reads its config again" "$(watch_while read_config_again)"; expect_soon "the plugin is told again" draws_always 1

python3 "$(dirname "$0")/lock_screen.py" 3 >"$TEST_DIR/lock" & locker=$!; expect_soon "the screen is locked" 'grep -c locked "$TEST_DIR/lock"' 1; sleep 0.5; screenshot Virtual-1 chosen-locked
expect "then a capture is only black" "$(magick "$SCREENSHOT_DIR/chosen-locked.png" -format '%k %[fx:maxima]' info:)" "1 0"; wait $locker; sleep 0.5

echo "== the plugin goes away"
expect_unseen "the window isn't seen then either" "$(watch_while 'run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; sleep 3')"; expect_soon "the bar says so at once" problem_count 1; screenshot Virtual-1 chosen-plugin-gone
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; expect_soon "until it is back" problem_count 0
stop_bar; expect_unseen "without the bar, everything is still hidden" "$(watch_while 'sleep 3')"; start_bar; record_focus; close_window

echo "== the switches"
write_config <<<"{ $bar_config }"; open_window other; expect_soon "it isn't on" draws_always 0
ostrobar settings section captures; sleep 1.5; tab_to "switch: Show only the apps I choose*"; press_key $SPACE; expect_soon "the switch turns it on" 'config_value captures' '{"onlyChosenApps": true}'
sleep 1; tab_to "switch: Show: ostrobar.test.other*"; press_key $SPACE; expect_soon "and an app is chosen" 'config_value captures' '{"onlyChosenApps": true, "chosenApps": ["ostrobar.test.other"]}'; press_key $ESC $ESC; move_cursor 900 600; sleep 0.5
expect_seen "it is seen" "$(watch_while 'sleep 1.5')"
click $(tab_value capture 'round(tab["x"] + 14), round(tab["y"] + tab["height"] / 2)'); sleep 1.5; expect "the capture card says what others see" "$(is_on_screen 'Others see only your wallpaper and: ostrobar.test.other')" yes
tab_to "switch: Show: ostrobar.test.other*"; press_key $SPACE; expect_soon "the app can be turned off there" 'config_value captures' '{"onlyChosenApps": true}'; press_key $ESC $ESC; move_cursor 900 600; sleep 0.5
expect_unseen "and isn't seen any more" "$(watch_while 'sleep 3')"
write_config <<<"{ $bar_config }"; expect_soon "when it is turned off, the plugin rests" draws_always 0; expect_seen "and the window is seen again" "$(watch_while 'sleep 1.5')"
expect "and so is the bar" "$([ "$(bar_picture)" = "$picture_without_bar" ] && echo missing || echo there)" there; close_window
finish "the capture plugin isn't running"
