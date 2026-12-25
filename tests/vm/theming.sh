# bash tests/vm/theming.sh: the other apps take the bar's theme, and let go of it. On the test VM's own Hyprland and settings,
# which are put back; the files go to a home of the test's own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
systemd-detect-virt -q || { echo "only in a VM: it changes the desktop's settings"; exit 1; }
set_desktop() { gsettings set org.gnome.desktop.interface "$1" "$2"; }
desktop_value() { gsettings get org.gnome.desktop.interface "$1" | tr -d "'"; }
DESKTOP_KEYS="cursor-theme color-scheme gtk-theme icon-theme font-name monospace-font-name"; declare -A DESKTOP_BEFORE; for desktop_key in $DESKTOP_KEYS; do DESKTOP_BEFORE[$desktop_key]=$(desktop_value $desktop_key); done
trap 'stop_bar; for desktop_key in $DESKTOP_KEYS; do set_desktop $desktop_key "${DESKTOP_BEFORE[$desktop_key]}"; done; timeout 5 hyprctl reload config-only >/dev/null; timeout 5 hyprctl setcursor "${DESKTOP_BEFORE[cursor-theme]:-Adwaita}" 24 >/dev/null; pkill -x hyprpaper; rm -rf "${TEST_DIR:?}"' EXIT
# gsettings reads its file from the test's config folder, but the service writes to the user's.
ln -s ~/.config/dconf "$TEST_DIR/config/dconf"
export XDG_DATA_HOME=$TEST_DIR/data; THEME_DIR=$TEST_DIR/state/ostrobar/theme
border_color() { timeout 5 hyprctl getoption general:col.active_border | grep -oE '[0-9a-f]{8}' | head -1; }
file_has() { grep -qs "$2" "$1" && echo yes || echo no; }
# expect_soon DESCRIPTION WANTED COMMAND…: checks that COMMAND prints WANTED within 5 s
expect_soon() { local description=$1 wanted=$2; shift 2; for _ in $(seq 50); do [ "$("$@")" = "$wanted" ] && break; sleep 0.1; done; expect "$description" "$("$@")" "$wanted"; }
# Give every theme a picture, so that none is downloaded from the museum.
mkdir -p "$TEST_DIR/walls"; WALLPAPER_DIR=$(cd "$TEST_DIR/walls" && pwd -P); python3 "$REPO/tests/vm/pictures.py" "$WALLPAPER_DIR"
bar_config='"bar": { "left": ["clock"] }, "wallpaper": { "pictures": { "default": "'$WALLPAPER_DIR'/usual.png", "nord": "'$WALLPAPER_DIR'/nord.png" } }'
own_border=$(border_color)

# The bar runs the programs that are beside its own. This folder has all of them, and writes down each time ostrobar-theming is run.
REAL_PROGRAMS_DIR=$(dirname "$BIN") PROGRAMS_DIR=$TEST_DIR/programs; mkdir "$PROGRAMS_DIR"; ln -s "$REAL_PROGRAMS_DIR"/ostrobar-* "$PROGRAMS_DIR/"; rm "$PROGRAMS_DIR/ostrobar-theming"
printf '#!/bin/sh\necho run >>"%s/theming-runs"\nexec "%s/ostrobar-theming" "$@"\n' "$TEST_DIR" "$REAL_PROGRAMS_DIR" >"$PROGRAMS_DIR/ostrobar-theming"; chmod +x "$PROGRAMS_DIR/ostrobar-theming"
cp "$BIN" "$PROGRAMS_DIR/ostrobar"; BIN=$PROGRAMS_DIR/ostrobar; export OSTROBAR_SHIPPED=$REPO
theming_run_count() { cat "$TEST_DIR/theming-runs" 2>/dev/null | wc -l; }

echo "== not the user's desktop: files only"
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\" }"; start_bar
expect_soon "kitty's theme file is written" yes file_has "$THEME_DIR/kitty.conf" nord/dark
expect_soon "hyprlock's file has its texts in the bar's language" yes file_has "$THEME_DIR/hyprlock.conf" "ob_password = Password"
expect "hyprlock shows today's date in full, in the bar's language" "$(eval "$(sed -n 's/^$ob_date = //p' "$THEME_DIR/hyprlock.conf")")" "$(LC_ALL=en_GB.UTF-8 date +'%A, %-d %B %Y')"
expect "fastfetch takes its config" "$(file_has "$TEST_DIR/config/fastfetch/config.jsonc" "$THEME_DIR/fastfetch-logo.txt")" yes; cp "$THEME_DIR/fastfetch-logo.txt" "$SHOTS/"
expect "Hyprland is left alone" "$(border_color)" "$own_border"
stop_bar

echo "== the user's desktop"
export OSTROBAR_LIVE=1
rm -r "$THEME_DIR"; start_bar
nord_color=$(sed -n 's/.*active_border *= .*rgba(\([0-9a-f]*\)ff)", .*/\1/p' "$THEME_DIR/hyprland.lua" | head -1)
expect_soon "Hyprland's border gets the theme's colour" "ff$nord_color" border_color
expect_soon "GTK is dark" prefer-dark desktop_value color-scheme
expect_soon "and has its theme" Ostrobar desktop_value gtk-theme
main_layout=$(timeout 5 hyprctl devices -j | python3 -c 'import json, sys; print(next(keyboard["layout"] for keyboard in json.load(sys.stdin)["keyboards"] if keyboard["main"]))')
echo "     the layouts $main_layout are: $(sed -n 's/^$ob_layout = //p' "$THEME_DIR/hyprlock.conf")"
ostrobar theme set everforest/light >/dev/null
expect_soon "kitty's file follows when the theme changes" yes file_has "$THEME_DIR/kitty.conf" everforest/light
expect_soon "GTK is light" prefer-light desktop_value color-scheme
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\", \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"
expect_soon "left out: Hyprland's own border" "$own_border" border_color
expect "kitty's file is gone" "$(file_has "$THEME_DIR/kitty.conf" .)" no
expect "GTK keeps the theme when only other apps are left out" "$(file_has "$TEST_DIR/config/gtk-4.0/gtk.css" nord/dark)" yes
expect_soon "and it's said" yes file_has "$BAR_LOG" "kitty: its own colours"
runs_before=$(theming_run_count); write_config <<<"{ $bar_config, \"theme\": \"nord/dark\", \"reduceMotion\": true, \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"; sleep 1.2
expect "a setting that isn't about the theme doesn't run ostrobar-theming again" "$((runs_before > 0)) $(theming_run_count)" "1 $runs_before"
stop_bar

echo "== browsers: made-up profiles"
FIREFOX_DIR=$TEST_DIR/config/mozilla/firefox; CHROMIUM_DIR=$TEST_DIR/config/chromium/Default; mkdir -p "$FIREFOX_DIR/a.default" "$CHROMIUM_DIR"
printf '[Profile0]\nPath=a.default\nDefault=1\n' >"$FIREFOX_DIR/profiles.ini"; echo '{"a":{"b":1}}' >"$CHROMIUM_DIR/Preferences"
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\" }"; start_bar
expect_soon "Firefox's profile gets the theme's colours" yes file_has "$FIREFOX_DIR/a.default/chrome/ostrobar.css" gruvbox/dark
expect "and its settings" "$(file_has "$FIREFOX_DIR/a.default/user.js" legacyUserProfileCustomizations)" yes
expect_soon "Chromium takes GTK's" yes file_has "$CHROMIUM_DIR/Preferences" '"system_theme":1'
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\", \"themeApps\": { \"firefox\": false, \"chromium\": false } }"
expect_soon "left out: as it was" '{"a":{"b":1}}' cat "$CHROMIUM_DIR/Preferences"
expect "the files in Firefox's profile are removed when it's left out" "$(ls -A "$FIREFOX_DIR/a.default/chrome" "$FIREFOX_DIR/a.default/user.js" 2>/dev/null | grep -c 'css\|js')" 0
stop_bar

echo "== the wallpaper"
shown_wallpaper() { readlink "$THEME_DIR/wallpaper"; }
# The colour of a point on the screen where there is no window, as r,g,b
screen_color() { timeout 5 grim -g "640,500 1x1" -t ppm - | tail -c3 | od -An -tu1 | xargs | tr ' ' ,; }
printf 'splash = false\nipc = true\n' >"$TEST_DIR/hyprpaper.conf"; hyprpaper -c "$TEST_DIR/hyprpaper.conf" >"$TEST_DIR/hyprpaper.log" 2>&1 & disown; sleep 1.5
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\" }"; start_bar
expect_soon "the theme's one of yours" "$WALLPAPER_DIR/nord.png" shown_wallpaper; expect_soon "on the screen" 200,170,40 screen_color
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\" }"; expect_soon "another theme: the default" "$WALLPAPER_DIR/usual.png" shown_wallpaper; expect_soon "on the screen too" 40,90,160 screen_color
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\", \"automations\": [ { \"from\": \"00:00\", \"to\": \"23:59\", \"wallpaper\": \"$WALLPAPER_DIR/snow.png\" } ] }"
expect_soon "an automation's picture becomes the wallpaper" "$WALLPAPER_DIR/snow.png" shown_wallpaper; expect_soon "on the screen as well" 240,240,240 screen_color
expect "and it says so" "$(ostrobar automations now | grep -c "wallpaper $WALLPAPER_DIR/snow.png until 23:59")" 1
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\" }"; expect_soon "its time over: the theme's" "$WALLPAPER_DIR/nord.png" shown_wallpaper
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\", \"themeApps\": { \"wallpaper\": false } }"; expect_soon "left out: the default" "$WALLPAPER_DIR/usual.png" shown_wallpaper
stop_bar

echo "== the cursor: Hyprland looks in the user's own folder"
if [ -d "$REPO/theming/cursor" ]; then
export XDG_DATA_HOME=$HOME/.local/share; ICONS_DIR=$XDG_DATA_HOME/icons
bar_cursor_theme() { sed -n 's/^Inherits=//p' "$ICONS_DIR/ostrobar-cursor/index.theme" 2>/dev/null; }
# The picture of the pointer, over the plain wallpaper
screenshot_cursor() { move_cursor 640 500; timeout 5 grim -c -g "630,490 40x40" "$SHOTS/$1.png"; }
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\", \"cursorColor\": \"#FFB000\", \"themeApps\": { \"cursor\": true } }"
start_bar; expect_soon "the bar's own cursor theme is made" yes file_has "$ICONS_DIR/ostrobar-cursor/index.theme" "Inherits=ostrobar-cursor-"; cursor_theme=$(bar_cursor_theme)
expect_soon "GTK has it" "$cursor_theme" desktop_value cursor-theme
expect "Hyprland finds its vectors" "$(python3 "$REPO/tests/vm/hyprcursor.py" ostrobar-cursor "$cursor_theme")" "left_ptr, default, wait 54; left_ptr, default, wait 54"
expect "and its colour's in them" "$(python3 -m zipfile -e "$ICONS_DIR/$cursor_theme/hyprcursors/left_ptr.hlc" "$TEST_DIR/hlc" && file_has "$TEST_DIR/hlc/01.svg" FFB000)" yes
screenshot_cursor cursor-amber
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\", \"cursorTheme\": \"Adwaita\", \"themeApps\": { \"cursor\": true } }"
expect_soon "an installed one, as it is" Adwaita desktop_value cursor-theme; expect "the bar's is gone" "$([ -e "$ICONS_DIR/$cursor_theme" ] && echo there)" ""
write_config <<<"{ $bar_config, \"theme\": \"gruvbox/dark\" }"
expect_soon "left out: the one before" "${DESKTOP_BEFORE[cursor-theme]}" desktop_value cursor-theme; cursor_theme_count() { ls "$ICONS_DIR" 2>/dev/null | grep -c ostrobar-cursor; }; expect_soon "and nothing's left" 0 cursor_theme_count
stop_bar; export XDG_DATA_HOME=$TEST_DIR/data
else echo "     no copy of Bibata in theming/cursor: not tried"; fi

echo "== the login screen"
sudo sh "$REPO/theming/apps/sddm/install.sh" >/dev/null; LOGIN_STATE_DIR=/var/lib/ostrobar-sddm
write_config <<<"{ $bar_config, \"theme\": \"nord/dark\" }"; start_bar
expect_soon "the login screen gets the theme" yes file_has "$LOGIN_STATE_DIR/theme.conf.user" nord/dark; expect "the login screen has its texts in the bar's language" "$(file_has "$LOGIN_STATE_DIR/theme.conf.user" "textLogin=Log in")" yes
login_wallpaper_state() { cmp -s "$WALLPAPER_DIR/nord.png" "$(sed -n 's/^background=//p' "$LOGIN_STATE_DIR/theme.conf.user")" && echo same; }; expect_soon "the wallpaper's copy" same login_wallpaper_state
timeout 8 sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/ostrobar >"$TEST_DIR/greeter.log" 2>&1 & GREETER_PID=$!; sleep 4; screenshot Virtual-1 login; wait $GREETER_PID
grep -iE 'error|warn' "$TEST_DIR/greeter.log" | head -5
stop_bar; sudo sh "$REPO/theming/apps/sddm/install.sh" --remove >/dev/null

echo "== a guest"
rm -r "$THEME_DIR"; OSTROBAR_GUEST=1 start_bar; sleep 1; expect "a guest bar writes no theme files" "$([ -e "$THEME_DIR" ] && echo there)" ""
grep -iE 'warn|error|panick' "$BAR_LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
