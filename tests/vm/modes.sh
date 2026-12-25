# bash tests/vm/modes.sh: another bar while a window's there, by a key and by a command, and the notifications meanwhile.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID $NOTIFIER_PID 2>/dev/null; pkill -x kitty; rm -rf "${TEST_DIR:?}"' EXIT
dispatch() { timeout 5 hyprctl dispatch "$1" >/dev/null; sleep 0.3; }
open_window() { timeout 5 hyprctl eval "hl.exec_cmd(\"$1 kitty --class $2 --title $2\", { workspace = \"$3\" })" >/dev/null; }
window_count() { timeout 5 hyprctl clients -j | grep -c "\"class\": \"$1\""; }
bar_layer_level() { timeout 5 hyprctl layers -j | python3 -c 'import json, sys
print(*{level for screen in json.load(sys.stdin).values() for level, layers in screen["levels"].items() for layer in layers if layer["namespace"] == "ostrobar"})'; }
active_window_class() { timeout 5 hyprctl activewindow -j | python3 -c 'import json, sys; print(json.load(sys.stdin).get("class"))'; }
send_notifications() { for notification in "$@"; do echo "$notification" >>"$TEST_DIR/app.input"; done; sleep 0.6; }
popup_layer_count() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-popups'; }
: >"$TEST_DIR/app.input"
write_config <<'C'
{ "bar": { "left": ["workspaces"], "right": ["notification", "clock"] }, "monitors": { "Virtual-1": { "left": ["clock"], "right": ["notification"] } },
  "modes": {
    "game": { "when": { "apps": ["^game_", "("], "steam": true, "background": true }, "bar": { "right": ["notification"] }, "aboveFullscreen": true,
              "startCommand": "kitty --class game_started", "notifications": { "popups": [], "bell": ["nobody"], "critical": true } },
    "film": { "when": { "apps": ["^film$"] }, "bar": { "center": ["clock"] } },
    "bare": { "bar": false } } }
C
dispatch 'hl.dsp.focus({ workspace = "1" })'; record_focus; start_bar
python3 "$REPO/tests/vm/notification_app.py" "$TEST_DIR/app.input" >"$TEST_DIR/app" 2>&1 & NOTIFIER_PID=$!
sleep 2

echo "== the windows decide"
expect "without a window that asks for one, no mode is on and the bar has its usual pills" "$(ostrobar mode get): $(pills_on_bar)" "none: clock notification"
open_window "" film "3 silent"; wait_until 'window_count film' 1 >/dev/null; sleep 0.5; expect "one on no screen: still none" "$(ostrobar mode get)" none
dispatch 'hl.dsp.focus({ workspace = "3" })'; expect "on a screen: its own rows, whatever the screen has" "$(wait_until 'ostrobar mode get' film): $(pills_on_bar)" "film: clock"; screenshot Virtual-1 modes-film
open_window "" game_one "4 silent"; expect "the first in the config, anywhere" "$(wait_until 'ostrobar mode get' game): $(pills_on_bar)" "game: notification"; expect "over fullscreen windows" "$(bar_layer_level)" 3

echo "== the notifications meanwhile"
send_notifications '{"title": "Anna", "body": "Lunch?"}' '{"title": "Bo"}'; expect "nothing pops up" "$(popup_layer_count)" 0; expect "the bell says that two notifications wait until the mode ends" "$(tab_text notification 0.4)" "button: Notifications, 0, 2 notifications are waiting until the mode ends"; screenshot Virtual-1 modes-held
send_notifications '{"title": "Fire", "hints": {"urgency": 2}}'; expect "but one that's critical" "$(popup_layer_count)" 1
take_announcements >/dev/null; pkill -f '[c]lass game_one'; expect "over: back to the next" "$(wait_until 'ostrobar mode get' film)" film; sleep 0.5; expect "under them again" "$(bar_layer_level)" 2
dispatch 'hl.dsp.focus({ workspace = "1" })'; expect "the mode ends when its window is on no screen, and the usual pills are back" "$(wait_until 'ostrobar mode get' none): $(pills_on_bar)" "none: clock notification"; sleep 0.5; screenshot Virtual-1 modes-back; expect "they're in the list" "$(tab_text notification 0.4)" "button: Notifications, 3"

echo "== more than there's room for"
open_window "" game_two "4 silent"; wait_until 'ostrobar mode get' game >/dev/null; for number in 1 2 3 4 5 6; do send_notifications "{\"title\": \"Number $number\"}"; done
pkill -f '[c]lass game_two'; expect "they pop up" "$(wait_until 'ostrobar mode get' none) $(wait_until popup_layer_count 1)" "none 1"; sleep 0.5; screenshot Virtual-1 modes-more; expect "all are in the list" "$(tab_text notification 0.4)" "button: Notifications, 9"

echo "== a game from Steam"
open_window "env SteamGameId=1" native "4 silent"; expect "whatever it's called" "$(wait_until 'ostrobar mode get' game)" game; pkill -f '[c]lass native'; expect "the mode ends when the game from Steam closes" "$(wait_until 'ostrobar mode get' none)" none

echo "== by its key"
expect "'mode toggle' starts the game, and no mode is on until its window is there" "$(ostrobar mode toggle)" none; expect "on, once its window is there" "$(wait_until 'ostrobar mode get' game)" game; expect "the game's window has the focus after 'mode toggle'" "$(wait_until active_window_class game_started)" game_started
expect "off, whatever the windows" "$(ostrobar mode toggle game): $(wait_until pills_on_bar "clock notification")" "none (by hand): clock notification"
dispatch 'hl.dsp.focus({ workspace = "1" })'; expect "'mode toggle game' turns the mode on again" "$(ostrobar mode toggle game)" game; expect "to its window" "$(wait_until active_window_class game_started)" game_started
ostrobar mode toggle game >/dev/null; pkill -f '[c]lass game_started'; expect "once they're gone the windows decide again" "$(wait_until 'ostrobar mode get' none)" none

echo "== by hand"
expect "a mode whose bar is false removes the bar" "$(ostrobar mode set bare): $(wait_until layer_count 0)" "bare (by hand): 0"; expect "'mode set auto' brings the bar back" "$(ostrobar mode set auto): $(wait_until pills_on_bar 'clock notification')" "none: clock notification"
expect "one that isn't there" "$(ostrobar mode set nope)" 'ostrobar: no mode "nope" (game, film, bare)'
echo "== its commands"
# Each command writes when it is done. The second one is slow.
mode_json() { printf '"%s": { "when": { "apps": ["^%s$"], "background": true }, "onStart": "sleep %s; echo %s on >>%s/commands-run", "onEnd": "echo %s off >>%s/commands-run; false" }' $1 $1 $2 $1 "$TEST_DIR" $1 "$TEST_DIR"; }
write_config <<<"{ \"bar\": { \"left\": [\"clock\"] }, \"modes\": { $(mode_json play 1.5), $(mode_json draw 0) } }"; : >"$TEST_DIR/commands-run"; commands_run() { paste -sd, "$TEST_DIR/commands-run"; }
sleep 3; expect "none's on: nothing's run" "$(commands_run)" ""
open_window "" play "4 silent"; expect "a mode that comes on runs its onStart command" "$(wait_until commands_run 'play on')" "play on"
"$BIN" restart; sleep 5; expect "the bar starts again: not once more" "$(ostrobar mode get) $(commands_run)" "play play on"
open_window "" play "4 silent"; sleep 1; pkill -of '[c]lass play'; sleep 4; expect "another of its windows is still there: it's on" "$(commands_run)" "play on"
for _ in 1 2 3; do pkill -f '[c]lass play'; sleep 1.2; open_window "" play "4 silent"; sleep 1.3; done; sleep 4; expect "gone for a moment, again and again: that's no end" "$(commands_run)" "play on"
pkill -f '[c]lass play'; open_window "" draw "4 silent"; wait_until 'ostrobar mode get' draw >/dev/null; expect "from one to another: its end, then the other's start" "$(wait_until commands_run 'play on,play off,draw on')" "play on,play off,draw on"
stop_bar; pkill -f '[c]lass draw'; sleep 0.5; start_bar; expect "it ended while the bar was off: its end is run" "$(wait_until commands_run 'play on,play off,draw on,draw off' 380)" "play on,play off,draw on,draw off"
open_window "" play "4 silent"; wait_until 'ostrobar mode get' play >/dev/null; sleep 2.4; pkill -f '[c]lass play'; expect "off waits for on" "$(wait_until 'commands_run | cut -d, -f5-' 'play on,play off')" "play on,play off"
finish 'config: "game": "\(" isn.t a pattern' 'the mode.s command failed: echo (draw|play) off'
