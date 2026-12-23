# bash tests/vm/network.sh: whether it's online, with a bus and a NetworkManager of its own: the computer's network is left alone.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $MANAGER $BUS $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
{ read -r ADDRESS; read -r BUS; } < <(dbus-daemon --session --fork --print-address --print-pid)
NM=org.freedesktop.NetworkManager AT=/org/freedesktop/NetworkManager
manager() { : >"$T/changes"; DBUS_SYSTEM_BUS_ADDRESS=$ADDRESS python3 "$REPO/tests/vm/service.py" $NM "{\"$AT\": {\"$NM\": {\"Connectivity\": $1}}}" "$T/changes" & MANAGER=$!; }
becomes() { echo "[\"$AT\", \"$NM\", {\"Connectivity\": $1}]" >>"$T/changes"; sleep 0.8; }
there() { o bar pills | grep -c '"pill":"network"'; }
says() { o bar navTo network >/dev/null; sleep 0.6; on; key $ESC; }
config <<<'{ "bar": { "left": ["network"] }, "hoverPeek": true }'
export DBUS_SYSTEM_BUS_ADDRESS=$ADDRESS
listen; begin
ok "no NetworkManager: not shown" "$(there)" 0
manager 4; sleep 1.5
ok "online" "$(there) $(says)" "1 button: Network, online"; point 600 600; shot Virtual-1 network-online
point 25 17; sleep 1; shot Virtual-1 network-hovered; ok "a card says it" "$(open)" '"open":"peek"'; point 600 600; sleep 0.6
becomes 1; ok "offline" "$(says)" "button: Network: offline"; shot Virtual-1 network-offline
becomes 2; ok "a page to log in on" "$(says)" "button: Network: you need to log in"; shot Virtual-1 network-login
becomes 3; ok "limited" "$(says)" "button: Network: limited"
becomes 0; ok "not known" "$(says)" "button: Network: checking…"
kill $MANAGER; sleep 1; ok "NetworkManager ends: gone" "$(there)" 0
manager 4; sleep 1.5; ok "and is back" "$(says)" "button: Network, online"
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
