# bash tests/vm/forms.sh: ⚙'s Automations page, and the wallpaper, the pointer and the fonts: with the keyboard, and what's written.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/walls"; W=$(cd "$T/walls" && pwd -P); python3 "$REPO/tests/vm/pictures.py" "$W"
mkdir -p "$T/data/icons/Zebra/cursors"; export XDG_DATA_HOME=$T/data
cat >"$CONFIG" <<'C'
// mine
{
    "theme": "nord/dark",
    "bar": { "left": ["clock"], "right": ["settings"] }
}
C
begin; listen; TABS=90
# type TEXT: into the field the keyboard is on, instead of what's there
type_() { key $ENTER 29+30; timeout 5 wtype -- "$1"; key $ENTER; sleep 0.5; }
auto() { says automations; }

echo "== the first automation"
o settings section automations; sleep 0.8; ok "nothing's written by looking" "$(auto)" null
to "button: Add an automation"; key $SPACE; sleep 0.8
ok "added" "$(auto)" '[{"from": "sunset", "to": "sunrise", "variant": "dark"}]'; shot Virtual-1 automation
to "toggle button: When: *"; ok "its time, in words" "$(on)" "toggle button: When: When it's dark"
to "toggle button: Starts: *"; key $SPACE $UP $ENTER; sleep 0.6; ok "before, and not how long: nothing's written" "$(auto)" '[{"from": "sunset", "to": "sunrise", "variant": "dark"}]'
to "*Starts: how long before*"; type_ 0:45; ok "how long before" "$(auto)" '[{"from": "sunset-00:45", "to": "sunrise", "variant": "dark"}]'
type_ soon; ok "not a time: as it was" "$(auto)" '[{"from": "sunset-00:45", "to": "sunrise", "variant": "dark"}]'; shot Virtual-1 wrong
to "toggle button: Repeats: *"; key $SPACE $DOWN $ENTER; sleep 0.6
ok "every week: today" "$(auto | grep -o '"repeat".*')" "\"repeat\": {\"every\": \"week\", \"days\": [\"$(LC_ALL=C date +%a | tr A-Z a-z)\"]}}]"
to "toggle button: rain"; key $SPACE; sleep 0.5; ok "in the rain" "$(auto | grep -o '"weather": [^,}]*')" '"weather": "rain"'
to "*Temperature: below"; type_ -3; ok "below -3" "$(auto | grep -o '"temperature": {[^}]*}')" '"temperature": {"below": -3}'
to "*: Night light"; key $SPACE; sleep 0.5; ok "a warm screen" "$(auto | grep -o '"nightLight": [0-9]*')" '"nightLight": 3500'
to "*: Start"; key $SPACE; sleep 0.5; ok "a command: nothing yet" "$(auto | grep -c launch)" 0; shot Virtual-1 filled
to "text: Start"; type_ true; ok "and now there is" "$(auto | grep -o '"launch": "[^"]*"')" '"launch": "true"'
ok "the keyboard's still in the field" "$(on)" "text: Start"; ok "the rest of the file is as it was" "$(head -1 "$CONFIG"; says theme)" $'// mine\n"nord/dark"'

echo "== more than one"
to "button: Add an automation"; key $SPACE; sleep 0.8
to "button: Move automation 2 up"; key $SPACE; sleep 0.8; ok "the second goes first" "$(auto | python3 -c 'import json, sys; print([len(a) for a in json.load(sys.stdin)][0])')" 3
to "button: Remove automation 1"; key $SPACE; sleep 0.8; to "button: Remove automation 1"; key $SPACE; sleep 0.8; ok "none left: nothing in the file" "$(auto) $(grep -c automations "$CONFIG")" "null 0"

echo "== the wallpaper"
o settings section theme; sleep 0.8; shown() { readlink "$T/state/ostrobar-rs/theme/wallpaper"; }
to "text: Wallpaper"; type_ "$W/nord.png"; sleep 2; ok "for the theme that's worn" "$(says wallpaper)" "{\"pictures\": {\"nord/dark\": \"$W/nord.png\"}}"
ok "and it's the one" "$(shown)" "$W/nord.png"; shot Virtual-1 wallpaper
to "button: Wallpaper: Restore default"; key $SPACE; sleep 1; ok "the theme's again" "$(says wallpaper)" null

echo "== the pointer"
to "*: Pointer"; key $SPACE; sleep 1; ok "follows the theme" "$(says themeApps)" '{"cursor": true}'
to "toggle button: Pointer: *"; key $SPACE; sleep 0.4; shot Virtual-1 pointers; until_listed() { n=0; until [ "$(says cursorTheme)" = '"Zebra"' ] || [ $((n += 1)) -gt 8 ]; do key $DOWN $ENTER; sleep 0.5; key $SPACE; done; }; until_listed
key $ESC; ok "an installed one" "$(says cursorTheme)" '"Zebra"'
o settings section theme; sleep 0.6; to "button: Pointer: Restore default"; key $SPACE; sleep 0.8; ok "the theme's" "$(says cursorTheme)" null
to "toggle button: Contrast: *"; key $SPACE $DOWN $ENTER; sleep 0.8; ok "readable" "$(says contrast)" '"readable"'; key $SPACE $UP $ENTER; sleep 0.8; ok "as the theme has it" "$(says contrast)" null

echo "== the apps' fonts"
o settings section look; sleep 0.8; F=$(fc-list --format '%{family[0]}\n' | sort -u | tail -1); echo "     $(fc-list --format '%{family[0]}\n' | sort -u | wc -l) of them, the last is $F"
to "toggle button: Apps: *"; key $SPACE; sleep 0.4; timeout 5 wtype -- "${F:1}"; sleep 0.5; shot Virtual-1 fonts; key $DOWN $ENTER; sleep 0.8; ok "some of its name is enough" "$(says fonts)" "{\"desktop\": \"$F\"}"
key $ESC $ESC

ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
