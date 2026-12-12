#!/usr/bin/env bash
# ⚙ → Theme's editor by the keyboard: opened, the hue moved → the bar shows the new colours at once
# (a patch of the panel compared in screenshots) but the apps in the theme wait (theming's kitty file
# unchanged); closed without saving → the colours as they were. Then a name typed (ydotool) and
# "Set palette" turned on and "Save as a new theme" → ~/.config/ostrobar/themes/<name>/dark.json, config.json's theme switched to it,
# the apps follow. Picking from the screen (hyprpicker, when installed): ⚙'s panel steps aside meanwhile and comes back. Your theme, config.json and the made theme put back. Needs grim, python-pillow and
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
    [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; cat "$keep" > "$C"
    for d in "$own"/*/; do d=$(basename "$d"); [[ " $had " == *" $d "* ]] || rm -rf "${own:?}/$d"; done
    rm -rf "$keep" "${shots:?}"; sleep 3
}
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
said() { local o; o=$(ipc bar navKey "${1:-none}"); o="${o##* says }"; o="${o#\"}"; echo "${o%\"}"; }
open_sec() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings section theme >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4; }
# to the stop that says $1, by Tab (forward; it stops at the section's end) or by ${2:-tab} (up: back)
to() { for _ in $(seq 1 60); do [[ "$(said "${2:-tab}")" == "$1"* ]] && return 0; done; echo "  no stop \"$1\""; return 1; }
# a patch of the panel's own background, beside the sections: its colour
patch() { grim -g "$(hyprctl -j monitors | python3 -c 'import json,sys; m=json.load(sys.stdin)[0]; print(f"{m["x"]+m["width"]//2+430},{m["y"]+m["height"]//2+200} 4x4")')" "$shots/$1.png"
          python3 -c "from PIL import Image; import sys; print('%02x%02x%02x' % Image.open(sys.argv[1]).convert('RGB').getpixel((1, 1)))" "$shots/$1.png"; }
make=$(say settings.editor_make_one); hue=$(say settings.editor_hue)

open_sec; before=$(patch before); kitty_before=$(md5sum < "$kitty")
to "$make" || exit 1; said enter >/dev/null; sleep 1.5
to "$hue" || exit 1
for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 1.5
during=$(patch during)
[ "$during" != "$before" ]; check "the hue moved: the bar shows the new colours ($before → $during)" $?
[ "$(md5sum < "$kitty")" = "$kitty_before" ]; check "…the apps wait (kitty's theme file unchanged)" $?
to "$(say settings.cancel)" up || exit 1; said enter >/dev/null; sleep 1.5
after=$(patch after)
[ "$after" = "$before" ]; check "closed without saving: the colours as they were ($after)" $?

# ⚙ closed meanwhile (Esc, a click outside): the bar's own colours back (a pill's background, left of its text)
pillpx() { read -r x y h < <(ipc bar pills | python3 -c 'import json,sys; p=[q for q in json.load(sys.stdin) if q["type"]=="clock"][0]; print(int(p["x"])+2, int(p["y"]), int(p["height"]))')
           grim -g "$x,$((y + h / 2)) 1x1" "$shots/p.png"; python3 -c "from PIL import Image; import sys; print('%02x%02x%02x' % Image.open(sys.argv[1]).convert('RGB').getpixel((0, 0)))" "$shots/p.png"; }
open_sec; to "$make" && said enter >/dev/null; sleep 1.5
to "$hue"; for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 1.5
pill_during=$(pillpx)
[ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 1.5
pill_closed=$(pillpx)
[ "$pill_closed" != "$pill_during" ]; check "⚙ closed while editing: the bar's own colours back ($pill_during → $pill_closed)" $?

# "Pick from the screen", clicked with the pointer: ⚙'s panel steps aside (what's under it can be
# picked: the patch shows the desktop) and hyprpicker comes up; a click picks, and the panel is back,
# the editor still in it (⚙ closing took the editor and hyprpicker with it)
if command -v hyprpicker >/dev/null; then
    desk=$(patch desk)
    open_sec; to "$make" && said enter >/dev/null; sleep 1.5
    to "$(say settings.editor_pick_from_the_screen)"
    read -r cx cy cw ch < <(ipc bar navKey none | grep -o '@[0-9]*,[0-9]* [0-9]*x[0-9]*' | head -1 | tr '@,x' '   ')
    ipc bar nav >/dev/null; sleep 0.5         # (the navigation off; ⚙ stays, pinned)
    glide --click $((cx + cw / 2)) $((cy + ch / 2)); sleep 2
    pgrep -x hyprpicker >/dev/null; check "picking: hyprpicker is up" $?
    [ "$(patch picking)" = "$desk" ]; check "…⚙'s panel stepped aside: the desktop under it shows" $?
    glide --click 20 400; sleep 1.5
    ! pgrep -x hyprpicker >/dev/null && [ "$(patch picked)" != "$desk" ]; check "…a click picks, ⚙'s panel back" $?
    ipc bar nav >/dev/null; sleep 0.4; to "$(say settings.editor_pick_from_the_screen)" >/dev/null; check "…the editor still in it" $?
    pkill -x hyprpicker; [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; sleep 1
else echo "skip: picking (no hyprpicker)"; fi
open_sec; to "$make" && said enter >/dev/null; sleep 1.5
to "$hue"; for _ in $(seq 1 60); do ipc bar navKey right >/dev/null; done; sleep 0.5
to "$(say settings.editor_set_palette)" && said enter >/dev/null; sleep 0.5
to "$(say settings.editor_name)" || exit 1
ydotool type -d 40 "xTesttema" >/dev/null; sleep 0.3; ydotool key 28:1 28:0 >/dev/null; sleep 0.5    # (Enter keeps it)
to "$(say settings.editor_save)" && { said enter >/dev/null; sleep 4; }
theme=$(grep -o '"theme": *"[^"]*"' "$C" | cut -d'"' -f4)
[[ "$theme" == *testtema/dark ]]; check "saved: config.json's theme is the new one ($theme)" $?
[ -f "$own/$theme.json" ] && grep -q '"made"' "$own/$theme.json"; check "…its file in your themes, with how it was made" $?
grep -q '"set": true' "$own/$theme.json"; check "…the set palette in it" $?
[ "$(md5sum < "$kitty")" != "$kitty_before" ]; check "…and the apps follow it" $?
exit $bad
