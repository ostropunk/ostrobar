# bash tests/vm/settings.sh: ⚙, used as a person would, with the mouse and the keyboard; and what becomes of their config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/giver "$T/config/ostrobar/pills/"
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
changed() { diff "$T/was" "$CONFIG" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$CONFIG" "$T/was"; }
open() { o bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
ESC=1 TAB=15 SPACE=57 LEFT=105 RIGHT=106 UP=103 DOWN=108
cat >"$CONFIG" <<'C'
// mine
{
    "theme": "everforest/dark",     // the one I like
    "look": {
        // rounder than most
        "radius": 8
    },
    "keyboardPeek": false,
    "bar": { "left": ["example", "giver"], "right": ["settings"] }
}
C
cp "$CONFIG" "$T/was"; begin; point 600 600; sleep 0.5; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5
X=$(o bar pills | python3 -c 'import json, sys; print(next(round(p["x"] + p["width"] / 2) for p in json.load(sys.stdin) if p["pill"] == "settings"))')

echo "== looking"
point $X 17; sleep 0.8; shot Virtual-1 quick; point 600 600; sleep 0.8
for page in theme look bar dateTime; do o settings section $page; sleep 0.7; shot Virtual-1 "page-$page"; done; ok "a section there isn't" "$(o settings section nope)" "ostrobar-rs: which section? theme, look, bar, dateTime, units, privacy, pills"
ok "open by a command" "$(open)" '"open":"full"'; o settings close; sleep 0.4; ok "and closed" "$(open)" ""; ok "nothing's written by looking" "$(changed)" ""

echo "== with the keyboard"
o bar navTo settings; sleep 0.4; key $SPACE; ok "it starts at the sections" "$(on)" "toggle button: Theme"; key $DOWN; ok "↓" "$(on)" "toggle button: Layout"; key $SPACE; sleep 0.3; ok "chosen, and still on it" "$(on)" "toggle button: Layout"; shot Virtual-1 keyboard
key $RIGHT; ok "→ into the page, level with it" "$(on)" "slider: Box corners"; key $UP; ok "↑" "$(on)" "slider: Size"; key $DOWN
key $RIGHT $RIGHT; sleep 1; ok "→ → on it: two more, and the comment stays" "$(changed)" '< "radius": 8 > "radius": 10'; ok "the card's still open" "$(open)" '"open":"full"'; ok "and the keyboard on it" "$(on)" "slider: Box corners"
key $TAB; ok "Tab: back to the theme's" "$(on)" "button: Box corners: Reset"; key $SPACE; sleep 0.8; ok "nothing left of one's own" "$(changed)" '< "look": { < // rounder than most < "radius": 10 < },' ; echo "     and the keyboard is on: $(on)"; key $ESC $ESC

echo "== a theme"
o settings section theme; sleep 0.6; n=0; until [ "$(on)" = "toggle button: Gruvbox, Light" ] || [ $((n += 1)) -gt 30 ]; do key $TAB; done; ok "found with Tab" "$(on)" "toggle button: Gruvbox, Light"; key $SPACE; sleep 1.2; shot Virtual-1 gruvbox
ok "written, and its comment stays" "$(changed)" '< "theme": "everforest/dark", // the one I like > "theme": "gruvbox/light", // the one I like'; ok "worn" "$(o theme get)" gruvbox/light; ok "still open, with the keyboard there" "$(open) $(on)" '"open":"full" toggle button: Gruvbox, Light'
o theme set nord >/dev/null; sleep 0.6; key $SPACE; sleep 1; ok "chosen here, it goes before one set by a command" "$(o theme get)" gruvbox/light; key $ESC

echo "== a slider, dragged"
o settings section look; sleep 0.7; shot Virtual-1 drag-0; point 849 91; ydotool click 0x40; for i in $(seq 12); do ydotool mousemove -x 8 -y 0; sleep 0.15; done; shot Virtual-1 drag-1; ok "nothing's changed while it's held" "$(changed)" ""; ydotool click 0x80; sleep 1.2; shot Virtual-1 drag-2; v=$(changed); ok "let go, it's written once, as it stands" "$(echo "$v" | grep -c 'look')" 1; echo "     $v"; ok "and the card's still open" "$(open)" '"open":"full"'; key $ESC; point 600 600

echo "== the bar"
o settings section bar; sleep 0.6; n=0; until [ "$(on)" = "toggle button: Language: English" ] || [ $((n += 1)) -gt 20 ]; do key $TAB; done; echo "     $(tail -14 "$T/focus" | paste -sd';')"; ok "the language" "$(on)" "toggle button: Language: English"
key $SPACE; sleep 0.4; shot Virtual-1 languages; key $UP $UP 28; sleep 1.2; shot Virtual-1 other-language; ok "another" "$(changed | grep -o '"language": "[a-z]*"')" "\"language\": \"$(o lang get)\""; echo "     $(o lang get)"
key $ESC $ESC; grep -c . "$CONFIG" >/dev/null; ok "a pill that hasn't said so can't" "$(o giver manage | grep -c "hasn't said")" 1
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|didn't" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
