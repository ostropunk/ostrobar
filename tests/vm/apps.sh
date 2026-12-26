# bash tests/vm/apps.sh: ⚙'s apps in the theme, what the set-up sees to (accessibility, captures), and a picture from another pill as the
# wallpaper. The terminal is a stand-in: it only says what it would run.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
mkdir -p "$TEST_DIR/config/ostrobar/pills" "$TEST_DIR/walls" "$TEST_DIR/bin"; cp -r "$REPO/tests/vm/giver" "$TEST_DIR/config/ostrobar/pills/"
WALLPAPER_DIR=$(cd "$TEST_DIR/walls" && pwd -P); python3 "$REPO/tests/vm/make_wallpapers.py" "$WALLPAPER_DIR"
for app in kitty mpv zen-browser; do printf '#!/bin/sh\n' >"$TEST_DIR/bin/$app"; chmod +x "$TEST_DIR/bin/$app"; done; export PATH=$TEST_DIR/bin:$PATH
bar_config='"theme": "nord/dark", "bar": { "left": ["giver"], "right": ["settings"] }'
write_config <<<"{ $bar_config, \"extras\": { \"settings.wallpaper\": true } }"
start_bar; record_focus; TAB_LIMIT=60

echo "== the apps"
mkdir -p "$TEST_DIR/config/mpv"; echo 'include="~/.local/state/ostrobar/theme/mpv.conf"' >"$TEST_DIR/config/mpv/mpv.conf"
ostrobar settings section apps; sleep 1.2; screenshot Virtual-1 apps; expect "nothing's written by looking" "$(config_value themeApps)" null
tab_to "*: kitty"; expect "one that's on" "$(focused)" "switch: kitty"
tab_to "button: kitty: Copy"; press_key $SPACE; sleep 0.8; expect "its line, copied" "$(timeout 5 wl-paste -n | grep -c '^include .*/theme/kitty.conf$')" 1; screenshot Virtual-1 copied
tab_to "*: mpv"; press_key $TAB; expect "one that has its line needs nothing" "$(focused | grep -c Copy)" 0
tab_to "*: kitty"; press_key $SPACE; sleep 1; expect "turning kitty off is written in the config" "$(config_value themeApps)" '{"kitty": false}'; expect "and its line isn't asked for" "$(for _ in $(seq 60); do move_focus $TAB; focused; done | grep -o 'switch: kitty\|kitty: Copy' | sort -u)" "switch: kitty"
press_key $ESC $ESC

echo "== what the set-up sees to"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s/terminal"\n' "$TEST_DIR" >"$TEST_DIR/bin/kitty"; export TERMINAL=kitty
mkdir -p "$TEST_DIR/config/hypr"; echo 'hl.env("XCURSOR_SIZE", "48")' >"$TEST_DIR/config/hypr/hyprland.lua"
stop_bar; write_config <<<"{ $bar_config, \"look\": { \"scale\": 110 } }"; start_bar; record_focus; TAB_LIMIT=60
take_terminal_command() { attempts=0; until [ -s "$TEST_DIR/terminal" ] || [ $((attempts += 1)) -gt 25 ]; do sleep 0.2; done; tail -1 "$TEST_DIR/terminal"; rm -f "$TEST_DIR/terminal"; }
ostrobar settings section accessibility; sleep 1.5; screenshot Virtual-1 access
tab_to "button: Choose and set up…"; expect "one that's set up, one that isn't" "$(for _ in $(seq 8); do press_key $UP; focused; done | grep -oE "(Zoom|Large cursor).*, (not )?set up" | sort -u | sed 's/ (.*)//' | paste -sd';')" "Large cursor, set up;Zoom, not set up"
tab_to "button: Choose and set up…"; press_key $SPACE; expect "a terminal, for that alone" "$(take_terminal_command)" --accessibility; expect "the card's out of its way" "$(card_state)" ""

echo "== the aids with a switch"
# gsettings reads its file from the test's config folder, but the service writes to the user's.
ln -sfn ~/.config/dconf "$TEST_DIR/config/dconf"
desktop_setting() { gsettings get "org.gnome.desktop.$1" "$2"; }
desktop_accessibility() { echo "$(desktop_setting interface text-scaling-factor) $(desktop_setting a11y.interface high-contrast) $(desktop_setting interface enable-animations)"; }
set_desktop_accessibility() { gsettings set org.gnome.desktop.interface text-scaling-factor "$1"; gsettings set org.gnome.desktop.a11y.interface high-contrast "$2"; gsettings set org.gnome.desktop.interface enable-animations "$3"; }
accessibility_before=$(desktop_accessibility); set_desktop_accessibility 1.5 false true
press_switch() { tab_to "switch: $1*"; press_key $SPACE; sleep 1.5; }
bar_accessibility() { echo "$(config_value look) $(config_value theme) $(config_value reduceMotion)"; }
ostrobar settings section accessibility; sleep 1.5
press_switch "Large text"; press_switch "High contrast"; press_switch "Less motion"; screenshot Virtual-1 access-on
expect "on in the bar" "$(bar_accessibility)" '{"scale": 125} "highcontrast/dark" true'; expect "and in other apps" "$(desktop_accessibility)" "1.25 true false"
press_switch "Large text"; press_switch "High contrast"; press_switch "Less motion"; screenshot Virtual-1 access-off
expect "off: the bar as it was" "$(bar_accessibility)" '{"scale": 110} "nord/dark" null'; expect "and the other apps" "$(desktop_accessibility)" "1.5 false true"
set_desktop_accessibility $accessibility_before; press_key $ESC $ESC
ostrobar settings section captures; sleep 1.5; screenshot Virtual-1 captures; tab_to "switch: Hide the bar"; press_key $SPACE; sleep 1; expect "left out of captures" "$(config_value captures)" '{"bar": "leftOut"}'; screenshot Virtual-1 captures-none
tab_to "switch: Hide the bar"; press_key $SPACE; sleep 1; expect "shown in captures again" "$(config_value captures)" null
tab_to "button: Hide all that is suggested"; press_key $SPACE; sleep 1; expect "all that is suggested is hidden" "$(config_value captures | grep -c '"passwordPrompts": "leftOut"')" 1; expect "and the button goes away" "$(is_on_screen "Hide all that is suggested")" no
screenshot Virtual-1 captures-suggested
tab_to "button: Install the capture plugin…"; press_key $SPACE; expect "'Install the capture plugin' runs the set-up with --capture" "$(take_terminal_command)" --capture
stop_bar; write_config <<<"{ $bar_config, \"extras\": { \"settings.wallpaper\": true } }"; start_bar; record_focus; TAB_LIMIT=60

echo "== a picture from another pill"
shown_wallpaper() { readlink "$TEST_DIR/state/ostrobar/theme/wallpaper"; }
wallpaper_setting() { config_value wallpaper; }
expect "⚙ takes them" "$(ostrobar giver targets picture)" settings.wallpaper
receipt=$(ostrobar giver send settings.wallpaper picture "$WALLPAPER_DIR/nord.png"); receipt_id=${receipt%% *}; echo "     $receipt"
expect "and says for what" "${receipt#* }" "Wallpaper for Nord Dark"; expect "for the theme that's worn" "$(wallpaper_setting)" "{\"pictures\": {\"nord/dark\": \"$WALLPAPER_DIR/nord.png\"}}"
wait_for_wallpaper() { attempts=0; until [ "$(shown_wallpaper)" = "$1" ] || [ $((attempts += 1)) -gt 25 ]; do sleep 0.2; done; shown_wallpaper; }
expect "a picture sent by another pill becomes the wallpaper" "$(wait_for_wallpaper "$WALLPAPER_DIR/nord.png")" "$WALLPAPER_DIR/nord.png"; expect "it's the one" "$(ostrobar giver state settings.wallpaper "$receipt_id")" active
ostrobar giver withdraw settings.wallpaper "$receipt_id" >/dev/null; sleep 1; expect "withdrawing the picture removes the wallpaper from the config" "$(wallpaper_setting)" null; expect "the sender is told that the withdrawn wallpaper is unknown" "$(ostrobar giver state settings.wallpaper "$receipt_id")" unknown
expect "two can't be" "$(ostrobar giver send settings.wallpaper picture "$WALLPAPER_DIR/nord.png
$WALLPAPER_DIR/snow.png")" "None You can only use one picture as the wallpaper"
expect "and what isn't one" "$(ostrobar giver send settings.wallpaper picture /etc/passwd)" "None no picture there"; expect "a refused picture isn't written in the config" "$(wallpaper_setting)" null
write_config <<<"{ $bar_config, \"themeApps\": { \"wallpaper\": false }, \"extras\": { \"settings.wallpaper\": true } }"; sleep 1.5
expect "left out of the theme: nobody takes them" "$(ostrobar giver targets picture)" ""
write_config <<<"{ $bar_config }"; sleep 1.5; expect "nor when it isn't turned on" "$(ostrobar giver targets picture)" ""

# A refused picture is told in a notification, and nothing in this test shows them.
finish 'settings: Failed to show notification: .*ServiceUnknown'
