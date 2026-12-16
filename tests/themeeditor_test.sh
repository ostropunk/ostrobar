#!/usr/bin/env bash
# ⚙ → Your own theme (the editor's section) by the keyboard: opened, the hue moved → the bar shows the new colours at once
# (a patch of the panel compared in screenshots) and the apps in the theme follow a moment later
# (theming's kitty file); Cancel → the colours as they were, the apps too. ⚙ closed while editing →
# kept as your theme "Current" (current/dark, config.json's theme), the colours stay; every row down to Name
# reachable. A colour's dot
# (Error) clicked, a colour typed in its row → set by hand at once, kept in "Current" (made.pins). Its
# colour square → the colour picker: a colour typed shows in it (its value, its name), ↑/→ move it, the strip its hue, kept only on Set. Then a name
# typed (ydotool), "Set palette" turned on and "Save as a new theme" → ~/.config/ostrobar/themes/<name>/dark.json,
# config.json's theme switched to it, the apps follow. Picking from the screen (hyprpicker, when installed): ⚙'s panel steps aside meanwhile and comes back. Your theme, config.json and the made theme put back. Needs grim, python-pillow and
# ydotoold (else: skipped).
#     tests/themeeditor_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
command -v grim >/dev/null && python3 -c "import PIL" 2>/dev/null || { echo "skip: needs grim and python-pillow"; exit 0; }
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1"; }
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
own="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/themes"; had=$(ls "$own" 2>/dev/null | tr '\n' ' ')
kitty="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/theme/kitty.conf"
shots=$(mktemp -d)
put_back() {
    # (⚙ closed with the editor open keeps what it made as "Current": that first, then the config back)
    [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 4; cat "$keep" > "$C"
    for d in "$own"/*/; do d=$(basename "$d"); [[ " $had " == *" $d "* ]] || rm -rf "${own:?}/$d"; done
    rm -rf "$keep" "${shots:?}"; sleep 3
}
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
# ⚙ on a section (default: the editor's own, "Your own theme"), the keyboard in it
open_sec() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings section "${1:-editor}" >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4; }
# a patch of the panel's own background, beside the sections: its colour
patch() { grim -g "$(hyprctl -j monitors | python3 -c 'import json,sys; m=json.load(sys.stdin)[0]; print(f"{m["x"]+m["width"]//2+430},{m["y"]+m["height"]//2+200} 4x4")')" "$shots/$1.png"
          python3 -c "from PIL import Image; import sys; print('%02x%02x%02x' % Image.open(sys.argv[1]).convert('RGB').getpixel((1, 1)))" "$shots/$1.png"; }
hue=$(say settings.editor_hue)

open_sec; before=$(patch before); kitty_before=$(md5sum < "$kitty")
navto "$hue" || exit 1
for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 1.5
during=$(patch during)
[ "$during" != "$before" ]; check "the hue moved: the bar shows the new colours ($before → $during)" $?
[ "$(md5sum < "$kitty")" != "$kitty_before" ]; check "…the apps follow (kitty's theme file changed)" $?
navto "$(say settings.editor_done)" backtab && navto "$(say settings.cancel)" || exit 1; navsays enter >/dev/null; sleep 2.5
after=$(patch after)
[ "$after" = "$before" ]; check "Cancel: the colours as they were ($after)" $?
[ "$(md5sum < "$kitty")" = "$kitty_before" ]; check "…the apps too" $?

# ⚙ closed meanwhile (Esc, a click outside): kept as "Current", the colours stay (a pill's background, left of its text)
pillpx() { read -r x y h < <(ipc bar pills | python3 -c 'import json,sys; p=[q for q in json.load(sys.stdin) if q["type"]=="clock"][0]; print(int(p["x"])+2, int(p["y"]), int(p["height"]))')
           grim -g "$x,$((y + h / 2)) 1x1" "$shots/p.png"; python3 -c "from PIL import Image; import sys; print('%02x%02x%02x' % Image.open(sys.argv[1]).convert('RGB').getpixel((0, 0)))" "$shots/p.png"; }
open_sec
navto "$hue"; for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 1.5
pill_during=$(pillpx)
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 4
pill_closed=$(pillpx)
[ "$pill_closed" = "$pill_during" ]; check "⚙ closed while editing: the colours stay ($pill_during → $pill_closed)" $?
[ "$(grep -o '"theme": *"[^"]*"' "$C" | cut -d'"' -f4)" = current/dark ] && grep -q '"made"' "$own/current/dark.json"
check "…kept as your theme Current (current/dark, how it was made)" $?
[ "$(ipc theme get)" = current/dark ]; check "…and the bar on it" $?
# the editor's section: every row reachable (its last, Name, in view by the keyboard)
open_sec; navto "$(say settings.editor_name)" >/dev/null; check "the editor's own section: down to its Name" $?
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 1

# a colour's dot clicked → its row below; a colour typed for it → set by hand, ringed, kept with the theme
open_sec
navto "$(say settings.editor_c_error)" || exit 1; navsays enter >/dev/null; sleep 0.5
navsays tab >/dev/null; navon "$(say settings.editor_c_error)" >/dev/null       # (past the other dots, to its field: its text selected)
ydotool type -d 40 "xff00ff" >/dev/null; ydotool key 28:1 28:0 >/dev/null; sleep 0.5
navto "$(say settings.editor_c_error): $(say settings.editor_worked_out)" >/dev/null; check "…set by hand: \"Worked out\" offered" $?
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 4
python3 -c 'import json,re,sys; t=re.sub(r"^\s*//.*$","",open(sys.argv[1]).read(),flags=re.M); d=json.loads(t); sys.exit(0 if d["made"].get("pins",{}).get("error")=="#ff00ff" and d["colors"]["error"]=="#ff00ff" else 1)' "$own/current/dark.json"
check "a colour set by hand: kept in Current (made.pins, colors.error #ff00ff)" $?
# its colour square → the picker; a colour typed → in the picker, not kept until Set
open_sec
err=$(say settings.editor_c_error); pickername="$err: $(say settings.editor_picker)"
navto "$err" && navsays enter >/dev/null; sleep 0.5
navto "$pickername" && navsays enter >/dev/null; sleep 0.8
navon "$err" >/dev/null && ydotool type -d 40 "x00ff00" >/dev/null; ydotool key 28:1 28:0 >/dev/null; sleep 0.5
w=$(navto "$pickername" >/dev/null && navsays none)
[[ "$w" == *"$(say bar.colour.green)"*00ff00* ]]; check "the colour picker shows what's typed, and its name ($w)" $?
navsays down >/dev/null; navsays left >/dev/null; w=$(navsays none)
[[ "$w" == *05fa05* ]]; check "…↓ darker, ← paler ($w)" $?
navto "$err: $(say settings.editor_hue)" >/dev/null && navsays right >/dev/null; w=$(navsays none)
[[ "$w" == *125°* ]]; check "…the strip beside it: → the next hue ($w)" $?
navon "$err" backtab >/dev/null; ydotool type -d 40 "x00ff00" >/dev/null; ydotool key 28:1 28:0 >/dev/null; sleep 0.5
navto "$err: $(say settings.editor_set)" && navsays enter >/dev/null; sleep 0.5
after=$(navsays none); [ "$after" = "$pickername" ]; check "…Set: the keyboard back on the colour's square, not the page's top ($after)" $?
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 4
python3 -c 'import json,re,sys; t=re.sub(r"^\s*//.*$","",open(sys.argv[1]).read(),flags=re.M); d=json.loads(t); sys.exit(0 if d["made"]["pins"].get("error")=="#00ff00" else 1)' "$own/current/dark.json"
check "…Set: kept (made.pins error #00ff00)" $?

# "Pick from the screen", clicked with the pointer: ⚙'s panel steps aside (what's under it can be
# picked: the patch shows the desktop) and hyprpicker comes up; a click picks, and the panel is back,
# the editor still in it (⚙ closing took the editor and hyprpicker with it)
if command -v hyprpicker >/dev/null; then
    desk=$(patch desk)
    open_sec
    navto "$(say settings.editor_pick_from_the_screen)"
    read -r cx cy cw ch < <(ipc bar navKey none | grep -o '@[0-9]*,[0-9]* [0-9]*x[0-9]*' | head -1 | tr '@,x' '   ')
    ipc bar nav >/dev/null; sleep 0.5         # (the navigation off; ⚙ stays, pinned)
    glide --click $((cx + cw / 2)) $((cy + ch / 2)); sleep 2
    pgrep -x hyprpicker >/dev/null; check "picking: hyprpicker is up" $?
    [ "$(patch picking)" = "$desk" ]; check "…⚙'s panel stepped aside: the desktop under it shows" $?
    glide --click 20 400; sleep 1.5
    ! pgrep -x hyprpicker >/dev/null && [ "$(patch picked)" != "$desk" ]; check "…a click picks, ⚙'s panel back" $?
    ipc bar nav >/dev/null; sleep 0.4; navto "$(say settings.editor_pick_from_the_screen)" >/dev/null; check "…the editor still in it" $?
    pkill -x hyprpicker; [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 1
else echo "skip: picking (no hyprpicker)"; fi
open_sec
navto "$hue"; for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 0.5
navto "$(say settings.editor_set_palette)" && navsays enter >/dev/null; sleep 0.5
navto "$(say settings.editor_name)" || exit 1
ydotool type -d 40 "xTesttema" >/dev/null; sleep 0.3; ydotool key 28:1 28:0 >/dev/null; sleep 0.5    # (Enter keeps it)
navto "$(say settings.editor_save)" && { navsays enter >/dev/null; sleep 4; }
theme=$(grep -o '"theme": *"[^"]*"' "$C" | cut -d'"' -f4)
[[ "$theme" == *testtema/dark ]]; check "saved: config.json's theme is the new one ($theme)" $?
[ -f "$own/$theme.json" ] && grep -q '"made"' "$own/$theme.json"; check "…its file in your themes, with how it was made" $?
grep -q '"set": true' "$own/$theme.json"; check "…the set palette in it" $?
[ "$(md5sum < "$kitty")" != "$kitty_before" ]; check "…and the apps follow it" $?
exit $bad
