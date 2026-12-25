# bash tests/vm/network.sh: whether it's online, with a bus and a NetworkManager of its own: the computer's network is left alone.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $MANAGER_PID $BUS_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
{ read -r BUS_ADDRESS; read -r BUS_PID; } < <(dbus-daemon --session --fork --print-address --print-pid)
NETWORK_MANAGER=org.freedesktop.NetworkManager MANAGER_PATH=/org/freedesktop/NetworkManager
start_network_manager() { : >"$TEST_DIR/changes"; DBUS_SYSTEM_BUS_ADDRESS=$BUS_ADDRESS python3 "$REPO/tests/vm/service.py" $NETWORK_MANAGER "{\"$MANAGER_PATH\": {\"$NETWORK_MANAGER\": {\"Connectivity\": $1}}}" "$TEST_DIR/changes" & MANAGER_PID=$!; }
set_connectivity() { echo "[\"$MANAGER_PATH\", \"$NETWORK_MANAGER\", {\"Connectivity\": $1}]" >>"$TEST_DIR/changes"; sleep 0.8; }
write_config <<<'{ "bar": { "left": ["network"] }, "hoverPeek": true }'
export DBUS_SYSTEM_BUS_ADDRESS=$BUS_ADDRESS
record_focus; start_bar
expect "no NetworkManager: not shown" "$(is_on_bar network)" 0
start_network_manager 4; sleep 1.5
expect "with full connectivity the pill is on the bar and says online" "$(is_on_bar network) $(tab_text network)" "1 button: Network, online"; move_cursor 600 600; screenshot Virtual-1 network-online
move_cursor 25 17; sleep 1; screenshot Virtual-1 network-hovered; expect "a card says it" "$(card_state)" '"open":"peek"'; move_cursor 600 600; sleep 0.6
set_connectivity 1; expect "without connectivity the pill says offline" "$(tab_text network)" "button: Network: offline"; screenshot Virtual-1 network-offline
set_connectivity 2; expect "a page to log in on" "$(tab_text network)" "button: Network: you need to log in"; screenshot Virtual-1 network-login
set_connectivity 3; expect "with limited connectivity the pill says limited" "$(tab_text network)" "button: Network: limited"
set_connectivity 0; expect "with unknown connectivity the pill says checking…" "$(tab_text network)" "button: Network: checking…"
kill $MANAGER_PID; sleep 1; expect "NetworkManager ends: gone" "$(is_on_bar network)" 0
start_network_manager 4; sleep 1.5; expect "and is back" "$(tab_text network)" "button: Network, online"
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
