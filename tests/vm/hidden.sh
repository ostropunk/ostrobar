# bash tests/vm/hidden.sh: that a hidden app is never in a capture, not even for one frame when it opens or closes, or when Hyprland reads its config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
# The line that loads the bar's files is added to Hyprland's own config, and taken away again.
HYPRLAND_CONFIG=~/.config/hypr/hyprland.lua; cp "$HYPRLAND_CONFIG" "$TEST_DIR/hyprland.before"
at_end 'pkill -f "[k]itty --class ostrobar.test.hidden"; cat "$TEST_DIR/hyprland.before" >"$HYPRLAND_CONFIG"; timeout 5 hyprctl reload >/dev/null'
RULES_FILE=$TEST_DIR/state/ostrobar/captures/hyprland.lua
open_window() { kitty --class ostrobar.test.hidden -o background=#ff00ff -o confirm_os_window_close=0 sleep 300 >/dev/null 2>&1 & WINDOW_PID=$!; disown; wait_until window_count 1 >/dev/null; sleep 0.5; }
close_window() { kill $WINDOW_PID; wait_until window_count 0 >/dev/null; sleep 0.7; }
window_count() { timeout 5 hyprctl clients | grep -c 'class: ostrobar.test.hidden'; }
# watch_while COMMAND: runs it while pictures are taken of the middle of the window. It prints how many showed the window and how many there were
watch_while() { rm -f "$TEST_DIR/stop"; python3 "$(dirname "$0")/watch_captures.py" "600,400 40x40" "$TEST_DIR/stop" >"$TEST_DIR/seen" & local watcher=$!; sleep 0.3; eval "$1"; touch "$TEST_DIR/stop"; wait $watcher; cat "$TEST_DIR/seen"; }
open_and_close() { for _ in 1 2 3 4 5; do open_window; close_window; done; }
read_config_again() { for _ in $(seq 15); do timeout 5 hyprctl reload >/dev/null; sleep 0.3; done; }
# expect_unseen TITLE SEEN: none of the pictures shows the window, and there are enough of them
expect_unseen() { echo "     $2"; expect "$1" "$((${2%% *} == 0 && ${2##* } > 30))" 1; }

echo "== the pictures can show the window"
write_config <<<'{ "bar": { "right": ["clock"] } }'; start_bar; open_window
seen=$(watch_while 'sleep 1'); echo "     $seen"; expect "a window that isn't hidden is in every picture" "$((${seen%% *} > 3 && ${seen%% *} == ${seen##* }))" 1; close_window

echo "== hidden in config.json"
write_config <<<'{ "bar": { "right": ["clock"] }, "captures": { "apps": { "ostrobar.test.hidden": "leftOut" } } }'
expect_soon "the bar writes the rules for Hyprland" 'grep -c "ostrobar.*test.*hidden" "$RULES_FILE"' 1
expect "the file with the shortcuts loads them" "$(wait_until 'grep -c "captures/hyprland.lua" "$TEST_DIR/state/ostrobar/keys/hyprland.lua"' 1)" 1
expect_unseen "it isn't seen when it opens or closes" "$(watch_while open_and_close)"
echo "pcall(dofile, \"$TEST_DIR/state/ostrobar/keys/hyprland.lua\")" >>"$HYPRLAND_CONFIG"; timeout 5 hyprctl reload >/dev/null; sleep 1; open_window
expect_unseen "nor when Hyprland reads its config again" "$(watch_while read_config_again)"
stop_bar; expect_unseen "not even without the bar" "$(watch_while read_config_again)"
finish
