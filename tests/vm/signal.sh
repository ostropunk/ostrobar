# bash tests/vm/signal.sh: the button to Signal (a terminal here), and its notifications left out of the bell's list.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS $APP 2>/dev/null; pkill -f "^kitty --class signal"; rm -rf "${T:?}"' EXIT
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
over() { timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(",".join(m["name"] for m in json.load(sys.stdin) if m["specialWorkspace"]["name"] == "special:made-up"))'; }
clients() { timeout 5 hyprctl -j clients | grep -c '"class": "signal"'; }
name() { o bar navTo "$1" >/dev/null; sleep 0.4; on; key $ESC; }
: >"$T/app.more"
config <<<'{ "bar": { "left": [{ "signal": { "workspace": "made-up", "command": "kitty --class signal --title \"Signal (3)\"" } }, "notification"] }, "extras": { "signal.notices": true } }'
begin; listen; python3 "$REPO/tests/vm/noteapp.py" "$T/app.more" >>"$T/app" 2>"$T/app.err" & APP=$!
X="$(soon 'o bar pills | grep -c signal' 1 >/dev/null; o bar pills | python3 -c 'import json, sys; t = next(p for p in json.load(sys.stdin) if p["pill"] == "signal"); print(round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2))')"
shot Virtual-1 signal-off; ok "not started" "$(name signal)" "button: Signal"
click $X; ok "started by the first click, and shown" "$(soon clients 1) $(soon over Virtual-1)" "1 Virtual-1"; point 600 600; shot Virtual-1 signal-on
ok "how many are unread" "$(soon 'name signal' 'button: Signal, 3')" "button: Signal, 3"
click $X; ok "hidden by the next" "$(soon over '')" ""; click $X; ok "shown again" "$(soon over Virtual-1) $(clients)" "Virtual-1 1"; click $X; point 600 600
echo "== its notifications"
send() { echo "$1" >>"$T/app.more"; sleep 0.8; }
pops() { timeout 5 hyprctl layers -j | grep -c 'ostrobar-rs-popups'; }
send '{"title": "Ada", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal-desktop"}}'; ok "its popup shows" "$(pops)" 1; shot Virtual-1 signal-popup
ok "it isn't counted in the bell" "$(name notification | grep -o 'Notifications, [0-9]*')" "Notifications, 0"
send '{"title": "Bo", "body": "Another app"}'; ok "another app's is" "$(name notification | grep -o 'Notifications, [0-9]*')" "Notifications, 1"
config <<<'{ "bar": { "left": ["signal", "notification"] } }'; sleep 1.5
send '{"title": "Cy", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal-desktop"}}'; ok "turned off: it's counted" "$(name notification | grep -o 'Notifications, [0-9]*')" "Notifications, 2"
grep -a 'warn:\|error:\|WARN\|panicked\|CRITICAL\|didn.t do' "$LOG" | head -5; cat "$T/app.err"; echo "$BAD failed"
