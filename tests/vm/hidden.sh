# bash tests/vm/hidden.sh: that a hidden app is never in a capture, not even for one frame when it opens or closes, or when Hyprland reads its config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
. "$(dirname "$0")/magenta_window.sh"
at_end restore_hyprland
RULES_FILE=$TEST_DIR/state/ostrobar/captures/hyprland.lua

echo "== the pictures can show the window"
write_config <<<'{ "bar": { "right": ["clock"] } }'; start_bar; open_window hidden
expect_seen "a window that isn't hidden is in every picture" "$(watch_while 'sleep 1')"; close_window

echo "== hidden in config.json"
write_config <<<'{ "bar": { "right": ["clock"] }, "captures": { "apps": { "ostrobar.test.hidden": "leftOut" } } }'
expect_soon "the bar writes the rules for Hyprland" 'grep -c "ostrobar.*test.*hidden" "$RULES_FILE"' 1
expect "the file with the shortcuts loads them" "$(wait_until 'grep -c "captures/hyprland.lua" "$TEST_DIR/state/ostrobar/keys/hyprland.lua"' 1)" 1
expect_unseen "it isn't seen when it opens or closes" "$(watch_while 'open_and_close hidden')"
load_bar_files; open_window hidden
expect_unseen "nor when Hyprland reads its config again" "$(watch_while read_config_again)"
stop_bar; expect_unseen "not even without the bar" "$(watch_while read_config_again)"
finish
