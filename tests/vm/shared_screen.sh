# bash tests/vm/shared_screen.sh: the virtual screen that the user can share instead of their own. The real plugin is loaded into the VM's Hyprland. It has
# to be built in ~/dev/capture (CAPTURE=…): it is a repository of its own, ostrobar-capture, and its own test looks at every frame of the screen.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
PLUGIN_FILE=${CAPTURE:-$HOME/dev/capture}/ostrobar-capture.so; [ -e "$PLUGIN_FILE" ] || { echo "no $PLUGIN_FILE"; exit 1; }
. "$(dirname "$0")/magenta_window.sh"
at_end 'run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; run_hyprctl output remove ostrobar-shared >/dev/null; restore_hyprland'
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null
bar_config='"bar": { "left": ["clock", "workspaces"], "right": ["settings"] }, "theme": "nord/dark", "language": "en"'
hidden='"apps": { "ostrobar.test.secret": "leftOut" }, "bar": "shown"'
# from_screen NAME EXPRESSION: what the Python expression says about that screen, which is `screen`, or "none" if there is no such screen
from_screen() { run_hyprctl monitors -j | python3 -c 'import json, sys
print(next((eval(sys.argv[2]) for screen in json.load(sys.stdin) if screen["name"] == sys.argv[1]), "none"))' "$1" "$2"; }
shared_place() { from_screen ostrobar-shared '"{width}x{height} {x},{y} {activeWorkspace[name]}".format(**screen)'; }
real_place() { from_screen Virtual-1 '"{width}x{height} {x},{y}".format(**screen)'; }
bars_on() { run_hyprctl layers -j | python3 -c 'import json, sys
levels = json.load(sys.stdin).get(sys.argv[1], {"levels": {}})["levels"]
print(sum(layer["namespace"].startswith("ostrobar") for layers in levels.values() for layer in layers))' "$1"; }
focused_screen() { run_hyprctl monitors -j | python3 -c 'import json, sys; print(*[screen["name"] for screen in json.load(sys.stdin) if screen["focused"]])'; }
# shared_colour: whether the middle of the shared screen is magenta, black or something else
shared_colour() { grim -o ostrobar-shared -t ppm - | magick - -gravity center -crop 40x40+0+0 +repage -scale 1x1 -format '%[fx:r>0.9&&g<0.1&&b>0.9?1:(maxima<0.02?0:2)]' info: | sed 's/1/magenta/; s/0/black/; s/2/other/'; }
window_workspace() { run_hyprctl clients -j | python3 -c 'import json, sys; print(*[window["workspace"]["name"] for window in json.load(sys.stdin) if window["class"].startswith("ostrobar.test")])'; }
problem_count() { ostrobar config problems | grep -c "no extra screen to share"; }

echo "== without the plugin"
write_config <<<"{ $bar_config }"; start_bar; TAB_LIMIT=60; place_before=$(real_place)
ostrobar settings section captures; sleep 1.5; expect "a screen to share isn't offered" "$(is_on_screen 'Extra screen to share')" no; press_key $ESC $ESC
write_config <<<"{ $bar_config, \"captures\": { \"sharedScreen\": \"Virtual-1\" } }"
expect_soon "somebody who chooses it in the config is told that the plugin is missing" problem_count 1; expect "and there is no such screen" "$(shared_place)" none
write_config <<<"{ $bar_config }"; expect_soon "nothing is wrong any more" problem_count 0

echo "== with the plugin"
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; sleep 1; ostrobar settings section captures; sleep 1.5
expect "it is offered" "$(is_on_screen 'Extra screen to share')" yes; expect "but there is none until it is chosen" "$(shared_place)" none; screenshot Virtual-1 shared-offered; press_key $ESC $ESC; sleep 0.5
load_bar_files; write_config <<<"{ $bar_config, \"captures\": { \"sharedScreen\": \"Virtual-1\", $hidden } }"
expect_soon "it is as large as the real one, far away and with a workspace of its own" shared_place "${place_before% *} -20000,0 ostrobar-shared"
sleep 1.5; expect "the real screen is where it was" "$(real_place)" "$place_before"; expect "the user is still there" "$(focused_screen)" Virtual-1
expect "Hyprland has nothing to complain about" "$(run_hyprctl configerrors | tr -d '[:space:]')" ""
expect "the bar isn't on it" "$(bars_on ostrobar-shared)" 0; expect "and is still on the real one" "$(($(bars_on Virtual-1) > 0))" 1
grim -o Virtual-1 "$SCREENSHOT_DIR/shared-real.png"; grim -o ostrobar-shared "$SCREENSHOT_DIR/shared-copy.png"
expect "its workspace isn't in the bar" "$(is_on_screen ostrobar-shared)" no
open_window shown; expect_soon "it shows an open window" shared_colour magenta; close_window
open_window secret; sleep 1; expect "but not a hidden one" "$(shared_colour)" other; close_window
run_hyprctl dispatch 'hl.dsp.focus({ monitor = "ostrobar-shared" })' >/dev/null; expect_soon "somebody who comes to it is brought back" focused_screen Virtual-1
open_window shown; expect "a new window opens on the real screen" "$(window_workspace)" 1
read_config_again; expect_soon "it is the same when Hyprland has read its config again" shared_place "${place_before% *} -20000,0 ostrobar-shared"; expect_soon "and shows the window" shared_colour magenta
python3 "$(dirname "$0")/lock_screen.py" 3 >"$TEST_DIR/lock" & locker=$!; expect_soon "the screen is locked" 'grep -c locked "$TEST_DIR/lock"' 1; sleep 0.5; screenshot ostrobar-shared shared-locked
expect "then the shared one is only black" "$(magick "$SCREENSHOT_DIR/shared-locked.png" -format '%k %[fx:maxima]' info:)" "1 0"; wait $locker; expect_soon "and shows the window again afterwards" shared_colour magenta

echo "== what comes and goes"
stop_bar; expect "it stays without the bar, so that a restart doesn't end a meeting" "$(shared_colour)" magenta; start_bar; expect "and with the next one" "$(shared_colour)" magenta
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; expect_soon "the bar says when the plugin goes away" problem_count 1; expect_soon "then the screen is gone, since it would be an ordinary one" shared_place none
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; expect_soon "it is shown when the plugin is back" shared_colour magenta; expect_soon "and nothing is wrong" problem_count 0; close_window
stop_bar; write_config <<<"{ $bar_config }"; start_bar; expect_soon "one that an earlier bar left behind is removed" shared_place none
expect "the real screen is still where it was" "$(real_place)" "$place_before"
write_config <<<"{ $bar_config, \"captures\": { \"sharedScreen\": \"Virtual-1\" } }"; expect_soon "it is shared again" 'shared_place | cut -d" " -f3' ostrobar-shared; open_window shown
run_hyprctl eval 'hl.monitor({ output = "Virtual-1", disabled = true })' >/dev/null; expect_soon "it goes when the real screen is unplugged, so that no windows move there" shared_place none
run_hyprctl reload >/dev/null; expect_soon "it is back with the real one" shared_colour magenta; expect "the window is still on the user's workspace" "$(window_workspace)" 1; expect_soon "and so is the user" focused_screen Virtual-1; close_window
write_config <<<"{ $bar_config }"; expect_soon "and it can be turned off" shared_place none

echo "== the choice"
record_focus; ostrobar settings section captures; sleep 1.5; tab_to "*Extra screen to share*"; press_key $SPACE; sleep 0.7; press_key $DOWN $ENTER
expect_soon "it is chosen in the list" 'config_value captures' '{"sharedScreen": "Virtual-1"}'; expect_soon "and is there" 'shared_place | cut -d" " -f3' ostrobar-shared
sleep 1; screenshot Virtual-1 shared-chosen; tab_to "*Extra screen to share*"; press_key $SPACE; sleep 0.7; press_key $UP $ENTER; expect_soon "and none is chosen" shared_place none; expect_soon "the config has nothing left" 'config_value captures' null
finish "There is no extra screen to share"
