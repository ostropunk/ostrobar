# Helpers for hidden.sh, chosen.sh, shared_screen.sh and bar_copy.sh, which look for a magenta window in captures: `. tests/vm/magenta_window.sh` after probe.sh. The line that
# loads the bar's files is added to Hyprland's own config, and what was there is put back at the end.
HYPRLAND_CONFIG=~/.config/hypr/hyprland.lua; cp "$HYPRLAND_CONFIG" "$TEST_DIR/hyprland.before"
run_hyprctl() { timeout 5 hyprctl "$@"; }
restore_hyprland() { pkill -f "[k]itty --class ostrobar.test"; cat "$TEST_DIR/hyprland.before" >"$HYPRLAND_CONFIG"; run_hyprctl reload >/dev/null; }
load_bar_files() { echo "pcall(dofile, \"$TEST_DIR/state/ostrobar/keys/hyprland.lua\")" >>"$HYPRLAND_CONFIG"; run_hyprctl reload >/dev/null; sleep 1; }
# open_window NAME: opens a magenta window with the class ostrobar.test.NAME
open_window() { kitty --class "ostrobar.test.$1" -o background=#ff00ff -o confirm_os_window_close=0 sleep 300 >/dev/null 2>&1 & WINDOW_PID=$!; disown; wait_until window_count 1 >/dev/null; sleep 0.5; }
close_window() { kill $WINDOW_PID; wait_until window_count 0 >/dev/null; sleep 0.7; }
window_count() { run_hyprctl clients | grep -c 'class: ostrobar.test'; }
open_and_close() { for _ in 1 2 3 4 5; do open_window "$1"; close_window; done; }
read_config_again() { for _ in $(seq 15); do run_hyprctl reload >/dev/null; sleep 0.3; done; }
# watch_while COMMAND: runs it while pictures are taken of the middle of the window, or of WATCHED_AREA. It prints how many showed the window and how many there were
watch_while() { rm -f "$TEST_DIR/stop"; python3 "$(dirname "$0")/watch_captures.py" "${WATCHED_AREA:-600,400 40x40}" "$TEST_DIR/stop" >"$TEST_DIR/seen" & local watcher=$!; sleep 0.3; eval "$1"; touch "$TEST_DIR/stop"; wait $watcher; cat "$TEST_DIR/seen"; }
# expect_unseen TITLE SEEN: none of the pictures shows the window, and there are enough of them. expect_seen: all of them do
expect_unseen() { echo "     $2"; expect "$1" "$((${2%% *} == 0 && ${2##* } > 30))" 1; }
expect_seen() { echo "     $2"; expect "$1" "$((${2%% *} > 3 && ${2%% *} == ${2##* }))" 1; }
