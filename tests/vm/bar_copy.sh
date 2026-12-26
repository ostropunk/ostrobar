# bash tests/vm/bar_copy.sh: when a pill is hidden, captures show the rest of the bar, and the hidden pill isn't in a single picture. The user still
# sees it, with a border around it. The hidden pill is purple. The capture plugin has to be built in ~/dev/capture (CAPTURE=…), as for chosen.sh.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
PLUGIN_FILE=${CAPTURE:-$HOME/dev/capture}/ostrobar-capture.so; [ -e "$PLUGIN_FILE" ] || { echo "no $PLUGIN_FILE"; exit 1; }
. "$(dirname "$0")/magenta_window.sh"
at_end 'run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; restore_hyprland'
run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null
# configure LEFT CAPTURES [REST]
configure() { write_config <<<"{ \"theme\": \"nord/dark\", \"language\": \"en\", \"bar\": { \"left\": $1 }, \"captures\": $2 ${3:+, $3} }"; sleep 1.5; }
purple='{ "example": { "text": "🟪🟪🟪" } }'; mixed_box="[{ \"both\": [\"workspaces\", $purple, \"power\"] }]"; hidden='{ "pills": { "example": "leftOut" } }'
copy_count() { run_hyprctl layers | grep -c 'namespace: ostrobar-copy,'; }
# picture_of PILL: a sum of the middle of the pill's tab in a capture, without its corners
picture_of() { grim -g "$(tab_value "$1" 'f"{round(tab["x"]) + 10},{round(tab["y"]) + 2} {round(tab["width"]) - 20}x{round(tab["height"]) - 4}"')" -t ppm - | md5sum; }
# set_bar_hidden true|false: hides the bar's own layer, or shows it, so that a picture shows what the user sees
set_bar_hidden() { run_hyprctl eval "hl.layer_rule({ name = \"captured-ostrobar\", match = { namespace = \"^ostrobar\$\" }, no_screen_share = $1, no_anim = $1 })" >/dev/null; sleep 0.3; }
watch_pill() { WATCHED_AREA="$(tab_value example 'f"{round(tab["x"])},{round(tab["y"])} {round(tab["width"])}x{round(tab["height"])}"')"; }

echo "== nothing is hidden"
configure "$mixed_box" '{}'; start_bar; record_focus; watch_pill
expect_seen "the pill is in every picture" "$(watch_while 'sleep 1')"; expect "there is no copy" "$(copy_count)" 0
workspaces_picture=$(picture_of workspaces); names=$(names_on_screen | grep -v ':' | sort); screenshot Virtual-1 copy-nothing-hidden

echo "== a pill is hidden"
configure "$mixed_box" "$hidden"; expect "the bar has a copy" "$(copy_count)" 1; expect_unseen "the pill isn't in any picture" "$(watch_while 'sleep 2')"
expect "but the pill beside it is, as before" "$(picture_of workspaces)" "$workspaces_picture"; screenshot Virtual-1 copy-pill-hidden
expect "a screen reader finds the same things as before" "$(names_on_screen | grep -v ':' | sort)" "$names"
set_bar_hidden false; screenshot Virtual-1 copy-user-view; set_bar_hidden true
# border_pixels NAME: how many pixels in the pill's area have the theme's accent colour, which is the colour of the border around a hidden pill
border_pixels() { magick "$SCREENSHOT_DIR/$1.png" -crop "$(tab_value example 'f"{round(tab["width"]) + 16}x{round(tab["height"]) + 8}+{round(tab["x"]) - 8}+{max(0, round(tab["y"]) - 4)}"')" +repage -fill black -fuzz 6% +opaque "#8fbcbb" -fill white -opaque "#8fbcbb" -format '%[fx:round(mean*w*h)]' info:; }
expect "the user sees a border around it" "$(($(border_pixels copy-user-view) > 100))" 1; expect "others don't" "$(border_pixels copy-pill-hidden)" 0
expect_unseen "nor when its text changes" "$(watch_while 'for _ in 1 2 3; do configure "[{ \"both\": [\"workspaces\", { \"example\": { \"text\": \"🟪\" } }, \"power\"] }]" "$hidden"; configure "$mixed_box" "$hidden"; done')"
load_bar_files; expect_unseen "nor when Hyprland reads its config again" "$(watch_while read_config_again)"; expect_soon "the copy is still there" copy_count 1

echo "== cards"
WATCHED_AREA="0,40 600x400"; card_picture() { grim -g "$WATCHED_AREA" -t ppm - | md5sum; }; without_card=$(card_picture)
configure "$mixed_box" '{ "pills": { "power": "leftOut" } }'; click $(tab_center power); move_cursor 900 600; sleep 1; expect "the hidden pill's card is open" "$(tab_value power 'tab["open"]')" full
expect "a capture doesn't show it" "$(card_picture)" "$without_card"; screenshot Virtual-1 copy-hidden-card
set_bar_hidden false; expect "the user sees it" "$([ "$(card_picture)" = "$without_card" ] && echo no || echo yes)" yes; screenshot Virtual-1 copy-hidden-card-user; set_bar_hidden true; press_key $ESC; sleep 0.7
configure "$mixed_box" "$hidden"; click $(tab_center power); move_cursor 900 600; sleep 1; expect "a shown pill's card is in the capture" "$([ "$(card_picture)" = "$without_card" ] && echo no || echo yes)" yes; screenshot Virtual-1 copy-shown-card
watch_pill; expect_unseen "and the hidden pill beside it isn't" "$(watch_while 'sleep 1')"; press_key $ESC; sleep 0.7

echo "== several bars"
bars='"theme": "nord/dark", "language": "en", "bar": { "left": ["workspaces", '$purple'], "bottom": { "left": ["power"] }, "side": { "left": { "width": "wide", "top": ["launcher"], "middle": ["workspaces"], "bottom": ["power"] } } }'
write_config <<<"{ $bars }"; sleep 1.5; screenshot Virtual-1 copy-bars-before; before=$(magick "$SCREENSHOT_DIR/copy-bars-before.png" -crop 200x766+0+34 +repage rgb:- | md5sum)
write_config <<<"{ $bars, \"captures\": $hidden }"; sleep 1.5; expect "each has a copy" "$(copy_count)" 3; screenshot Virtual-1 copy-bars
expect "in the same place" "$(magick "$SCREENSHOT_DIR/copy-bars.png" -crop 200x766+0+34 +repage rgb:- | md5sum)" "$before"

echo "== another pill is hidden too"
configure "$mixed_box" '{ "pills": { "power": "leftOut" } }'; watch_pill; expect_seen "the pill is shown at first" "$(watch_while 'sleep 0.5')"
configure "$mixed_box" '{ "pills": { "power": "leftOut", "example": "leftOut" } }'; expect_unseen "and then never again" "$(watch_while 'sleep 1')"; expect "there is still one copy" "$(copy_count)" 1

echo "== the list of notifications"
bell_box="[{ \"both\": [$purple, \"notification\"] }]"; configure "$bell_box" '{}'; bell_picture=$(picture_of notification)
configure "$bell_box" "$hidden"; expect "it is hidden with the pill" "$([ "$(picture_of notification)" = "$bell_picture" ] && echo shown || echo hidden)" hidden; screenshot Virtual-1 copy-bell
configure "$bell_box" '{ "pills": { "example": "leftOut" }, "popups": "shown" }'; expect "unless the popups are shown" "$(picture_of notification)" "$bell_picture"

echo "== another program has a panel"
# The program that came first is outermost, so the panel is started before the bar
stop_bar; python3 "$(dirname "$0")/panel.py" 40 & panel=$!; sleep 1.5; start_bar; configure "$mixed_box" "$hidden"
copy_place() { run_hyprctl layers -j | python3 -c 'import json, sys; print(*{l["y"] for s in json.load(sys.stdin).values() for ls in s["levels"].values() for l in ls if l["namespace"] == "ostrobar"})'; }
expect_soon "the bar is below it" copy_place 40; sleep 1; screenshot Virtual-1 copy-panel
power_with_offset() { grim -g "$(tab_value power "f'{round(tab[\"x\"]) + 10},{round(tab[\"y\"]) + 2 + $1} {round(tab[\"width\"]) - 20}x{round(tab[\"height\"]) - 4}'")" -t ppm - | md5sum; }
pushed_picture=$(power_with_offset 40); kill "$panel"; expect_soon "the bar moves up when the panel closes" copy_place 0; sleep 1; expect "and the copy follows it" "$(power_with_offset 0)" "$pushed_picture"

echo "== the whole bar is hidden"
configure "$mixed_box" '{ "pills": { "example": "leftOut" }, "bar": "leftOut" }'; expect "then there is no copy" "$(copy_count)" 0
configure "$mixed_box" '{ "pills": { "example": "leftOut", "exampel": "leftOut" } }'; expect "nor when a pill's name is misspelled" "$(copy_count)" 0
configure "$mixed_box" "$hidden"; expect "it comes back" "$(copy_count)" 1; watch_pill
expect_unseen "the pill isn't seen when the plugin goes away" "$(watch_while 'run_hyprctl plugin unload "$PLUGIN_FILE" >/dev/null; sleep 2')"; expect "and there is no copy" "$(copy_count)" 0
run_hyprctl plugin load "$PLUGIN_FILE" >/dev/null; expect_soon "until the plugin is back" copy_count 1
expect "Hyprland has nothing to complain about" "$(run_hyprctl configerrors | tr -d '[:space:]')" ""
expect_unseen "nor when the bar starts again" "$(watch_while 'stop_bar; start_bar; sleep 1')"
finish
