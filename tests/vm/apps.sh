# bash tests/vm/apps.sh: ⚙'s apps in the theme, what the set-up sees to (accessibility, captures), and a picture from another pill as the
# wallpaper. The terminal is a stand-in: it only says what it would run.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills" "$T/walls" "$T/bin"; cp -r "$REPO/tests/vm/giver" "$T/config/ostrobar/pills/"
W=$(cd "$T/walls" && pwd -P); python3 "$REPO/tests/vm/pictures.py" "$W"
for app in kitty mpv zen-browser; do printf '#!/bin/sh\n' >"$T/bin/$app"; chmod +x "$T/bin/$app"; done; export PATH=$T/bin:$PATH
bar='"theme": "nord/dark", "bar": { "left": ["giver"], "right": ["settings"] }'
config <<<"{ $bar, \"extras\": { \"settings.wallpaper\": true } }"
begin; listen; TABS=60

echo "== the apps"
mkdir -p "$T/config/mpv"; echo 'include="~/.local/state/ostrobar/theme/mpv.conf"' >"$T/config/mpv/mpv.conf"
o settings section apps; sleep 1.2; shot Virtual-1 apps; ok "nothing's written by looking" "$(says themeApps)" null
to "*: kitty"; ok "one that's on" "$(on)" "switch: kitty"
to "button: kitty: Copy"; key $SPACE; sleep 0.8; ok "its line, copied" "$(timeout 5 wl-paste -n | grep -c '^include .*/theme/kitty.conf$')" 1; shot Virtual-1 copied
to "*: mpv"; key $TAB; ok "one that has its line needs nothing" "$(on | grep -c Copy)" 0
to "*: kitty"; key $SPACE; sleep 1; ok "off" "$(says themeApps)" '{"kitty": false}'; ok "and its line isn't asked for" "$(for _ in $(seq 60); do key $TAB; on; done | grep -c 'kitty: Copy')" 0
key $ESC $ESC

echo "== what the set-up sees to"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s/terminal"\n' "$T" >"$T/bin/kitty"; export TERMINAL=kitty
mkdir -p "$T/config/hypr"; echo 'hl.env("XCURSOR_SIZE", "48")' >"$T/config/hypr/hyprland.lua"
end; config <<<"{ $bar, \"look\": { \"scale\": 110 } }"; begin; listen; TABS=60
ran() { n=0; until [ -s "$T/terminal" ] || [ $((n += 1)) -gt 25 ]; do sleep 0.2; done; tail -1 "$T/terminal"; rm -f "$T/terminal"; }
o settings section access; sleep 1.5; shot Virtual-1 access
to "button: Choose and set up…"; ok "one that's set up, one that isn't" "$(for _ in $(seq 8); do key $UP; on; done | grep -oE "(Zoom|Large cursor).*, (not )?set up" | sort -u | sed 's/ (.*)//' | paste -sd';')" "Large cursor, set up;Zoom, not set up"
to "button: Choose and set up…"; key $SPACE; ok "a terminal, for that alone" "$(ran)" --access; ok "the card's out of its way" "$(open)" ""

echo "== the aids with a switch"
# gsettings reads its file from the test's config folder, but the service writes to the user's.
ln -sfn ~/.config/dconf "$T/config/dconf"
desk() { gsettings get "org.gnome.desktop.$1" "$2"; }
others() { echo "$(desk interface text-scaling-factor) $(desk a11y.interface high-contrast) $(desk interface enable-animations)"; }
as_it_was() { gsettings set org.gnome.desktop.interface text-scaling-factor "$1"; gsettings set org.gnome.desktop.a11y.interface high-contrast "$2"; gsettings set org.gnome.desktop.interface enable-animations "$3"; }
had=$(others); as_it_was 1.5 false true
turn() { to "switch: $1*"; key $SPACE; sleep 1.5; }
bar_has() { echo "$(says look) $(says theme) $(says reduceMotion)"; }
o settings section access; sleep 1.5
turn "Large text"; turn "High contrast"; turn "Less motion"; shot Virtual-1 access-on
ok "on in the bar" "$(bar_has)" '{"scale": 125} "highcontrast/dark" true'; ok "and in other apps" "$(others)" "1.25 true false"
turn "Large text"; turn "High contrast"; turn "Less motion"; shot Virtual-1 access-off
ok "off: the bar as it was" "$(bar_has)" '{"scale": 110} "nord/dark" null'; ok "and the other apps" "$(others)" "1.5 false true"
as_it_was $had; key $ESC $ESC
o settings section captures; sleep 1.5; shot Virtual-1 captures; to "switch: Hide the bar"; key $SPACE; sleep 1; ok "left out of captures" "$(says captures)" '{"noBar": true}'; shot Virtual-1 captures-none
to "button: Install the capture plugin…"; key $SPACE; ok "the plugin" "$(ran)" --capture
end; config <<<"{ $bar, \"extras\": { \"settings.wallpaper\": true } }"; begin; listen; TABS=60

echo "== a picture from another pill"
shown() { readlink "$T/state/ostrobar/theme/wallpaper"; }
pictures() { says wallpaper; }
ok "⚙ takes them" "$(o giver targets picture)" settings.wallpaper
sent=$(o giver send settings.wallpaper picture "$W/nord.png"); id=${sent%% *}; echo "     $sent"
ok "and says for what" "${sent#* }" "Wallpaper for Nord Dark"; ok "for the theme that's worn" "$(pictures)" "{\"pictures\": {\"nord/dark\": \"$W/nord.png\"}}"
until_shown() { n=0; until [ "$(shown)" = "$1" ] || [ $((n += 1)) -gt 25 ]; do sleep 0.2; done; shown; }
ok "it's shown" "$(until_shown "$W/nord.png")" "$W/nord.png"; ok "it's the one" "$(o giver state settings.wallpaper "$id")" active
o giver withdraw settings.wallpaper "$id" >/dev/null; sleep 1; ok "taken back" "$(pictures)" null; ok "unknown then" "$(o giver state settings.wallpaper "$id")" unknown
ok "two can't be" "$(o giver send settings.wallpaper picture "$W/nord.png
$W/snow.png")" "None You can only use one picture as the wallpaper"
ok "and what isn't one" "$(o giver send settings.wallpaper picture /etc/passwd)" "None no picture there"; ok "nothing's written" "$(pictures)" null
config <<<"{ $bar, \"themeApps\": { \"wallpaper\": false }, \"extras\": { \"settings.wallpaper\": true } }"; sleep 1.5
ok "left out of the theme: nobody takes them" "$(o giver targets picture)" ""
config <<<"{ $bar }"; sleep 1.5; ok "nor when it isn't turned on" "$(o giver targets picture)" ""

ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
