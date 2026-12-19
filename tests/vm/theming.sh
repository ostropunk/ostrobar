# bash tests/vm/theming.sh: the other apps take the bar's theme, and let go of it. On the test VM's own Hyprland and settings,
# which are put back; the files go to a home of the test's own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
systemd-detect-virt -q || { echo "only in a VM: it changes the desktop's settings"; exit 1; }
set_() { gsettings set org.gnome.desktop.interface "$1" "$2"; }
get_() { gsettings get org.gnome.desktop.interface "$1" | tr -d "'"; }
KEYS="color-scheme gtk-theme icon-theme font-name monospace-font-name"; declare -A WAS; for k in $KEYS; do WAS[$k]=$(get_ $k); done
trap 'end; for k in $KEYS; do set_ $k "${WAS[$k]}"; done; timeout 5 hyprctl reload config-only >/dev/null; rm -rf "${T:?}"' EXIT
# (gsettings reads its file from the config folder, but the service writes the user's)
ln -s ~/.config/dconf "$T/config/dconf"
export XDG_DATA_HOME=$T/data; OUT=$T/state/ostrobar-rs/theme
border() { timeout 5 hyprctl getoption general:col.active_border | grep -oE '[0-9a-f]{8}' | head -1; }
has() { grep -qs "$2" "$1" && echo yes || echo no; }
# until WHAT IS COMMAND…: within 5 s
until_() { local what=$1 is=$2; shift 2; for _ in $(seq 50); do [ "$("$@")" = "$is" ] && break; sleep 0.1; done; ok "$what" "$("$@")" "$is"; }
bar='"bar": { "left": ["clock"] }'
mine=$(border)

echo "== not the user's desktop: files only"
config <<<"{ $bar, \"theme\": \"nord/dark\" }"; begin
until_ "kitty's file" yes has "$OUT/kitty.conf" nord/dark
ok "Hyprland is left alone" "$(border)" "$mine"
end

echo "== the user's desktop"
export OSTROBAR_LIVE=1
rm -r "$OUT"; begin
nord=$(sed -n 's/.*active_border *= .*rgba(\([0-9a-f]*\)ff)", .*/\1/p' "$OUT/hyprland.lua" | head -1)
until_ "Hyprland's border" "ff$nord" border
until_ "GTK is dark" prefer-dark get_ color-scheme
until_ "and has its theme" Ostrobar get_ gtk-theme
o theme set everforest/light >/dev/null
until_ "another theme" yes has "$OUT/kitty.conf" everforest/light
until_ "GTK is light" prefer-light get_ color-scheme
config <<<"{ $bar, \"theme\": \"nord/dark\", \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"
until_ "left out: Hyprland's own border" "$mine" border
ok "kitty's file is gone" "$(has "$OUT/kitty.conf" .)" no
ok "GTK's stays" "$(has "$T/config/gtk-4.0/gtk.css" nord/dark)" yes
until_ "and it's said" yes has "$LOG" "kitty: its own colours"
n=$(grep -c 'theme: ' "$LOG"); config <<<"{ $bar, \"theme\": \"nord/dark\", \"reduceMotion\": true, \"themeApps\": { \"hyprland\": false, \"kitty\": false } }"; sleep 1.2
ok "another setting: nothing's done" "$(grep -c 'theme: ' "$LOG")" "$n"
end

echo "== a guest"
rm -r "$OUT"; OSTROBAR_GUEST=1 begin; sleep 1; ok "does nothing" "$([ -e "$OUT" ] && echo there)" ""
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
