# bash tests/vm/lens.sh: the magnifying glass around the cursor. The real plugin is loaded into the VM's Hyprland. It has to be built in
# ~/dev/lens (LENS=…): it is a repository of its own, ostrobar-cursor-lens, with a test of its own for what it draws.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
PLUGIN_FILE=${LENS:-$HOME/dev/lens}/ostrobar-cursor-lens.so; [ -e "$PLUGIN_FILE" ] || { echo "no $PLUGIN_FILE"; exit 1; }
run_hyprctl() { timeout 5 hyprctl "$@"; }
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; run_hyprctl reload >/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null
# The terminal that the install button opens writes what it was told to run
mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >>%s/ran\n' "$TEST_DIR" >"$TEST_DIR/bin/kitty"; chmod +x "$TEST_DIR/bin/kitty"; export PATH=$TEST_DIR/bin:$PATH TERMINAL=kitty
bar_config='"bar": { "left": ["clock"], "right": ["settings"] }, "theme": "nord/dark", "language": "en"'
lens_value() { run_hyprctl cursorlens | python3 -c 'import json, sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1" 2>/dev/null; }
border_color() { run_hyprctl getoption plugin:cursor_lens:border_color; }

echo "== without the plugin"
write_config <<<"{ $bar_config }"; start_bar; record_focus; TAB_LIMIT=60
expect "it says so" "$(ostrobar lens state)" none; expect "and how to get it" "$(ostrobar lens toggle)" "ostrobar: the lens isn't installed (ostrobar setup --lens)"
ostrobar settings section access; sleep 1.5; screenshot Virtual-1 lens-missing
tab_to "button: Install the magnifying glass…"; press_key $SPACE; expect "the button runs the set-up" "$(wait_until 'grep -c -- --lens "$TEST_DIR/ran"' 1)" 1

echo "== the plugin"
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; expect "the bar finds it" "$(wait_until 'ostrobar lens state' off)" off
sleep 1; expect "without settings of the bar's, Hyprland's hold" "$(lens_value zoom) $(lens_value size)" "2.0 320"
ostrobar settings section access; sleep 1.5; tab_to "switch: Magnifying glass around the cursor*"; press_key $SPACE; expect "the switch turns it on" "$(wait_until 'ostrobar lens state' on)" on; screenshot Virtual-1 lens-on; expect "and is shown as on" "$(wait_until "focused_details --state" on)" on
run_hyprctl cursorlens off >/dev/null; expect "⚙ shows the switch as off when another program turns the lens off" "$(wait_until "focused_details --state" off)" off; screenshot Virtual-1 lens-off
tab_to "*Enlargement*"; press_key $RIGHT $RIGHT; expect "→ on the slider makes the lens enlarge more" "$(wait_until 'lens_value zoom' 2.5)" 2.5; expect "and it's in the config" "$(config_value lens)" '{"zoom": 2.5}'
tab_to "switch: Show it in screenshots*"; press_key $SPACE; expect "seen in captures" "$(wait_until 'lens_value inCaptures' True)" True; screenshot Virtual-1 lens-settings; press_key $ESC $ESC

echo "== the config"
write_config <<<"{ $bar_config, \"lens\": { \"size\": 400, \"color\": \"accent\" } }"
expect "what is gone is as before, and the rest is set" "$(wait_until 'echo $(lens_value zoom) $(lens_value size) $(lens_value inCaptures)' '2.0 400 False')" "2.0 400 False"
color_before=$(border_color); write_config <<<"{ $bar_config, \"lens\": { \"size\": 400, \"color\": \"#ff0000\" } }"; sleep 1.5; expect "the border's colour" "$([ -n "$color_before" ] && [ -n "$(border_color)" ] && [ "$color_before" != "$(border_color)" ] && echo changed)" changed
run_hyprctl reload >/dev/null; expect "it's there after Hyprland reads its config again" "$(wait_until 'lens_value size' 400)" 400
ostrobar lens on; expect "'lens on' turns the lens on" "$(ostrobar lens state)" on; ostrobar lens toggle; expect "'lens toggle' turns the lens off again" "$(ostrobar lens state)" off
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; expect "the bar notices that it's gone" "$(ostrobar lens state)" none
stop_bar; expect "nothing in the log" "$(grep -vi 'gtk-\|mesa\|libEGL\|dconf' "$BAR_LOG" | grep -ci 'lens')" 0
[ $FAILED_COUNT = 0 ] || tail -20 "$BAR_LOG"
echo "$FAILED_COUNT failed"; [ $FAILED_COUNT = 0 ]
