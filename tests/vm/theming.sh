# bash tests/vm/theming.sh: the other apps take the bar's theme, and let go of it. On the test VM's own Hyprland and settings,
# which are put back; the files go to a home of the test's own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
systemd-detect-virt -q || { echo "only in a VM: it changes the desktop's settings"; exit 1; }
set_() { gsettings set org.gnome.desktop.interface "$1" "$2"; }
get_() { gsettings get org.gnome.desktop.interface "$1" | tr -d "'"; }
KEYS="cursor-theme color-scheme gtk-theme icon-theme font-name monospace-font-name"; declare -A WAS; for k in $KEYS; do WAS[$k]=$(get_ $k); done
trap 'end; for k in $KEYS; do set_ $k "${WAS[$k]}"; done; timeout 5 hyprctl reload config-only >/dev/null; timeout 5 hyprctl setcursor "${WAS[cursor-theme]:-Adwaita}" 24 >/dev/null; pkill -x hyprpaper; rm -rf "${T:?}"' EXIT
# gsettings reads its file from the test's config folder, but the service writes to the user's.
ln -s ~/.config/dconf "$T/config/dconf"
export XDG_DATA_HOME=$T/data; OUT=$T/state/ostrobar/theme
border() { timeout 5 hyprctl getoption general:col.active_border | grep -oE '[0-9a-f]{8}' | head -1; }
has() { grep -qs "$2" "$1" && echo yes || echo no; }
# until WHAT IS COMMAND…: waits up to 5 s until COMMAND prints IS
until_() { local what=$1 is=$2; shift 2; for _ in $(seq 50); do [ "$("$@")" = "$is" ] && break; sleep 0.1; done; ok "$what" "$("$@")" "$is"; }
# Give every theme a picture, so that none is downloaded from the museum.
mkdir -p "$T/walls"; W=$(cd "$T/walls" && pwd -P); python3 "$REPO/tests/vm/pictures.py" "$W"
bar='"bar": { "left": ["clock"] }, "wallpaper": { "pictures": { "default": "'$W'/usual.png", "nord": "'$W'/nord.png" } }'
mine=$(border)

echo "== not the user's desktop: files only"
config <<<"{ $bar, \"theme\": \"nord/dark\" }"; begin
until_ "kitty's file" yes has "$OUT/kitty.conf" nord/dark
until_ "hyprlock's words" yes has "$OUT/hyprlock.conf" "ob_password = Password"
ok "its date" "$(eval "$(sed -n 's/^$ob_date = //p' "$OUT/hyprlock.conf")")" "$(LC_ALL=en_GB.UTF-8 date +'%A, %-d %B %Y')"
ok "fastfetch takes its config" "$(has "$T/config/fastfetch/config.jsonc" "$OUT/fastfetch-logo.txt")" yes; cp "$OUT/fastfetch-logo.txt" "$SHOTS/"
ok "Hyprland is left alone" "$(border)" "$mine"
end

echo "== the user's desktop"
export OSTROBAR_LIVE=1
rm -r "$OUT"; begin
nord=$(sed -n 's/.*active_border *= .*rgba(\([0-9a-f]*\)ff)", .*/\1/p' "$OUT/hyprland.lua" | head -1)
until_ "Hyprland's border" "ff$nord" border
until_ "GTK is dark" prefer-dark get_ color-scheme
until_ "and has its theme" Ostrobar get_ gtk-theme
main=$(timeout 5 hyprctl devices -j | python3 -c 'import json, sys; print(next(k["layout"] for k in json.load(sys.stdin)["keyboards"] if k["main"]))')
echo "     the layouts $main are: $(sed -n 's/^$ob_layout = //p' "$OUT/hyprlock.conf")"
o theme set everforest/light >/dev/null
until_ "another theme" yes has "$OUT/kitty.conf" everforest/light
until_ "GTK is light" prefer-light get_ color-scheme
config <<<"{ $bar, \"theme\": \"nord/dark\", \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"
until_ "left out: Hyprland's own border" "$mine" border
ok "kitty's file is gone" "$(has "$OUT/kitty.conf" .)" no
ok "GTK's stays" "$(has "$T/config/gtk-4.0/gtk.css" nord/dark)" yes
until_ "and it's said" yes has "$LOG" "kitty: its own colours"
n=$(grep -c 'ostrobar-theming: ' "$LOG"); config <<<"{ $bar, \"theme\": \"nord/dark\", \"reduceMotion\": true, \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"; sleep 1.2
ok "another setting: nothing's done" "$(grep -c 'ostrobar-theming: ' "$LOG")" "$n"
end

echo "== browsers: made-up profiles"
F=$T/config/mozilla/firefox; C=$T/config/chromium/Default; mkdir -p "$F/a.default" "$C"
printf '[Profile0]\nPath=a.default\nDefault=1\n' >"$F/profiles.ini"; echo '{"a":{"b":1}}' >"$C/Preferences"
config <<<"{ $bar, \"theme\": \"gruvbox/dark\" }"; begin
until_ "Firefox's colours" yes has "$F/a.default/chrome/ostrobar.css" gruvbox/dark
ok "and its settings" "$(has "$F/a.default/user.js" legacyUserProfileCustomizations)" yes
until_ "Chromium takes GTK's" yes has "$C/Preferences" '"system_theme":1'
config <<<"{ $bar, \"theme\": \"gruvbox/dark\", \"themeApps\": { \"firefox\": false, \"chromium\": false } }"
until_ "left out: as it was" '{"a":{"b":1}}' cat "$C/Preferences"
ok "Firefox too" "$(ls -A "$F/a.default/chrome" "$F/a.default/user.js" 2>/dev/null | grep -c 'css\|js')" 0
end

echo "== the wallpaper"
wall() { readlink "$OUT/wallpaper"; }
# The colour of a point on the screen where there is no window, as r,g,b
dot() { timeout 5 grim -g "640,500 1x1" -t ppm - | tail -c3 | od -An -tu1 | xargs | tr ' ' ,; }
printf 'splash = false\nipc = true\n' >"$T/hyprpaper.conf"; hyprpaper -c "$T/hyprpaper.conf" >"$T/hyprpaper.log" 2>&1 & disown; sleep 1.5
config <<<"{ $bar, \"theme\": \"nord/dark\" }"; begin
until_ "the theme's one of yours" "$W/nord.png" wall; until_ "on the screen" 200,170,40 dot
config <<<"{ $bar, \"theme\": \"gruvbox/dark\" }"; until_ "another theme: the default" "$W/usual.png" wall; until_ "on the screen too" 40,90,160 dot
config <<<"{ $bar, \"theme\": \"nord/dark\", \"automations\": [ { \"from\": \"00:00\", \"to\": \"23:59\", \"wallpaper\": \"$W/snow.png\" } ] }"
until_ "an automation's" "$W/snow.png" wall; until_ "on the screen as well" 240,240,240 dot
ok "and it says so" "$(o automations now | grep -c "wallpaper $W/snow.png until 23:59")" 1
config <<<"{ $bar, \"theme\": \"nord/dark\" }"; until_ "its time over: the theme's" "$W/nord.png" wall
config <<<"{ $bar, \"theme\": \"nord/dark\", \"themeApps\": { \"wallpaper\": false } }"; until_ "left out: the default" "$W/usual.png" wall
end

echo "== the cursor: Hyprland looks in the user's own folder"
if [ -d "$REPO/theming/cursor" ]; then
export XDG_DATA_HOME=$HOME/.local/share; I=$XDG_DATA_HOME/icons
made() { sed -n 's/^Inherits=//p' "$I/ostrobar-cursor/index.theme" 2>/dev/null; }
# The picture of the pointer, over the plain wallpaper
pointer() { point 640 500; timeout 5 grim -c -g "630,490 40x40" "$SHOTS/$1.png"; }
config <<<"{ $bar, \"theme\": \"gruvbox/dark\", \"cursorColor\": \"#FFB000\", \"themeApps\": { \"cursor\": true } }"
begin; until_ "made" yes has "$I/ostrobar-cursor/index.theme" "Inherits=ostrobar-cursor-"; first=$(made)
until_ "GTK has it" "$first" get_ cursor-theme
ok "Hyprland finds its vectors" "$(python3 "$REPO/tests/vm/hyprcursor.py" ostrobar-cursor "$first")" "left_ptr, default, wait 54; left_ptr, default, wait 54"
ok "and its colour's in them" "$(python3 -m zipfile -e "$I/$first/hyprcursors/left_ptr.hlc" "$T/hlc" && has "$T/hlc/01.svg" FFB000)" yes
pointer cursor-amber
config <<<"{ $bar, \"theme\": \"gruvbox/dark\", \"cursorTheme\": \"Adwaita\", \"themeApps\": { \"cursor\": true } }"
until_ "an installed one, as it is" Adwaita get_ cursor-theme; ok "the bar's is gone" "$([ -e "$I/$first" ] && echo there)" ""
config <<<"{ $bar, \"theme\": \"gruvbox/dark\" }"
until_ "left out: the one before" "${WAS[cursor-theme]}" get_ cursor-theme; left() { ls "$I" 2>/dev/null | grep -c ostrobar-cursor; }; until_ "and nothing's left" 0 left
end; export XDG_DATA_HOME=$T/data
else echo "     no copy of Bibata in theming/cursor: not tried"; fi

echo "== the login screen"
sudo sh "$REPO/theming/apps/sddm/install.sh" >/dev/null; S=/var/lib/ostrobar-sddm
config <<<"{ $bar, \"theme\": \"nord/dark\" }"; begin
until_ "its file" yes has "$S/theme.conf.user" nord/dark; ok "its words" "$(has "$S/theme.conf.user" "textLogin=Log in")" yes
copy() { cmp -s "$W/nord.png" "$(sed -n 's/^background=//p' "$S/theme.conf.user")" && echo same; }; until_ "the wallpaper's copy" same copy
timeout 8 sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/ostrobar >"$T/greeter.log" 2>&1 & GREETER=$!; sleep 4; shot Virtual-1 login; wait $GREETER
grep -iE 'error|warn' "$T/greeter.log" | head -5
end; sudo sh "$REPO/theming/apps/sddm/install.sh" --remove >/dev/null

echo "== a guest"
rm -r "$OUT"; OSTROBAR_GUEST=1 begin; sleep 1; ok "does nothing" "$([ -e "$OUT" ] && echo there)" ""
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
