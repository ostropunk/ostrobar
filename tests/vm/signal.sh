# bash tests/vm/signal.sh: the button to Signal (a terminal here), and its notifications left out of the bell's list.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID $NOTIFIER_PID 2>/dev/null; pkill -f "^kitty --class signal"; rm -rf "${TEST_DIR:?}"' EXIT
signal_screens() { timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(",".join(monitor["name"] for monitor in json.load(sys.stdin) if monitor["specialWorkspace"]["name"] == "special:made-up"))'; }
signal_window_count() { timeout 5 hyprctl -j clients | grep -c '"class": "signal"'; }
: >"$TEST_DIR/app.more"
write_config <<<'{ "bar": { "left": [{ "signal": { "workspace": "made-up", "command": "kitty --class signal --title \"Signal (3)\"" } }, "notification"] }, "extras": { "signal.notices": true } }'
start_bar; record_focus; python3 "$REPO/tests/vm/noteapp.py" "$TEST_DIR/app.more" >>"$TEST_DIR/app" 2>"$TEST_DIR/app.err" & NOTIFIER_PID=$!
SIGNAL_POINT="$(wait_until 'ostrobar bar pills | grep -c signal' 1 >/dev/null; tab_center signal)"
screenshot Virtual-1 signal-off; expect "before Signal is started, the tab only says Signal" "$(tab_text signal)" "button: Signal"
click $SIGNAL_POINT; expect "started by the first click, and shown" "$(wait_until signal_window_count 1) $(wait_until signal_screens Virtual-1)" "1 Virtual-1"; move_cursor 600 600; screenshot Virtual-1 signal-on
expect "how many are unread" "$(wait_until 'tab_text signal' 'button: Signal, 3')" "button: Signal, 3"
click $SIGNAL_POINT; expect "hidden by the next" "$(wait_until signal_screens '')" ""; click $SIGNAL_POINT; expect "the next click shows Signal again, without starting another" "$(wait_until signal_screens Virtual-1) $(signal_window_count)" "Virtual-1 1"; click $SIGNAL_POINT; move_cursor 600 600
echo "== its notifications"
send_notification() { echo "$1" >>"$TEST_DIR/app.more"; sleep 0.8; }
popup_layer_count() { timeout 5 hyprctl layers -j | grep -c 'ostrobar-popups'; }
send_notification '{"title": "Ada", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal-desktop"}}'; expect "its popup shows" "$(popup_layer_count)" 1; screenshot Virtual-1 signal-popup
expect "it isn't counted in the bell" "$(tab_text notification | grep -o 'Notifications, [0-9]*')" "Notifications, 0"
send_notification '{"title": "Bo", "body": "Another app"}'; expect "another app's is" "$(tab_text notification | grep -o 'Notifications, [0-9]*')" "Notifications, 1"
write_config <<<'{ "bar": { "left": ["signal", "notification"] } }'; sleep 1.5
send_notification '{"title": "Cy", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal-desktop"}}'; expect "turned off: it's counted" "$(tab_text notification | grep -o 'Notifications, [0-9]*')" "Notifications, 2"
grep -a 'warn:\|error:\|WARN\|panicked\|CRITICAL\|didn.t do' "$BAR_LOG" | head -5; cat "$TEST_DIR/app.err"; echo "$FAILED_COUNT failed"
