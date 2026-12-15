#!/usr/bin/env bash
# ⚙'s drop-downs are lists over the page (pills/settings/DropDown.qml), on ⚙ → Units' Temperature:
# by the keyboard, Enter opens it on the current choice and the keyboard stays in it (navModal);
# Esc closes it, back on the button, the page's stops back; Enter, to Fahrenheit, Enter: picked
# (config.json), back on the button. By the mouse, a click opens it under the button and a click
# outside closes it, picking nothing (the place under the button compared in screenshots).
# The fonts' list (Theme; a search in it, typed with wtype): Esc in the search closes it, back on that font's row.
# config.json put back.
#     tests/settingsdropdown_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
command -v grim >/dev/null && python3 -c "import PIL" 2>/dev/null || { echo "skip: needs grim and python-pillow"; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1"; }
temp=$(say settings.temperature); celsius=$(say settings.celsius_c); fahrenheit=$(say settings.fahrenheit_f)
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
shots=$(mktemp -d)
put_back() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; cat "$keep" > "$C"; rm -rf "$keep" "${shots:?}"; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
open_sec() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings section units >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4; }
to_button() { for _ in $(seq 1 30); do [[ "$(navsays tab)" == "$temp: "* ]] && return 0; done; echo "  no $temp drop-down"; return 1; }
stops() { for _ in $(seq 1 12); do navsays tab; done | awk '!seen[$0]++' | tr '\n' '|'; }

open_sec; to_button || exit 1
btn=$(navsays); page=$(stops); open_sec; to_button
navsays enter >/dev/null; sleep 0.4; now=$(navsays)
[[ "$now" == "$celsius"* ]]; check "Enter: on the current choice ($now)" $?
# (Tab and Shift+Tab from there: every stop is one of its rows)
s="$(stops)$(for _ in 1 2 3; do navsays backtab; done | tr '\n' '|')"
! tr '|' '\n' <<<"$s" | grep . | grep -qv "^$celsius\|^$fahrenheit"; check "…the keyboard only in the list ($s)" $?
navsays esc >/dev/null; sleep 0.5; now=$(navsays)
[ "$now" = "$btn" ]; check "Esc: closed, back on the button ($now)" $?
[ "$(stops)" = "$page" ]; check "…the page's stops back" $?

open_sec; to_button; navsays enter >/dev/null; sleep 0.4
for _ in $(seq 1 4); do [[ "$(navsays)" == "$fahrenheit"* ]] && break; navsays tab >/dev/null; done
navsays enter >/dev/null; sleep 1; now=$(navsays)
[[ "$now" == "$temp: $fahrenheit"* ]]; check "a pick: back on the button ($now)" $?
grep -q '"temperature": *"fahrenheit"' "$C"; check "…written in config.json" $?
cat "$keep" > "$C"; sleep 2

open_sec; to_button; at=$(ipc bar navKey none); ipc bar nav >/dev/null; sleep 0.4
read -r bx by bw bh < <(grep -o 'button@[0-9]*,[0-9]* [0-9]*x[0-9]*' <<<"$at" | tr '@,x' '   ' | awk '{print $2, $3, $4, $5}')
cx=$((bx + bw / 2)); cy=$((by + bh / 2)); under="$bx,$((by + bh + 4)) ${bw}x50"
grim -g "$under" "$shots/before.png"
warp $cx $((cy + 80)); sleep 0.2; glide --click $cx $cy; sleep 0.8; grim -g "$under" "$shots/open.png"
glide --click $((cx + 300)) $((cy + 250)); sleep 0.8; grim -g "$under" "$shots/after.png"
differ() { python3 -c "
from PIL import Image, ImageChops; import sys
a, b = Image.open(sys.argv[1]).convert('RGB'), Image.open(sys.argv[2]).convert('RGB')
sys.exit(0 if ImageChops.difference(a, b).getbbox() else 1)" "$1" "$2"; }
differ "$shots/before.png" "$shots/open.png"; check "a click opens the list under the button" $?
! differ "$shots/before.png" "$shots/after.png"; check "a click outside closes it" $?
cmp -s "$keep" "$C"; check "…and picks nothing" $?

if command -v wtype >/dev/null; then
    rest; [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null
    ipc settings section theme >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4
    themes=$(say settings.the_theme_s); row=""
    for _ in $(seq 1 90); do row=$(navsays tab); [[ "$row" == *"$themes" ]] && break; done
    if [[ "$row" == *"$themes" ]]; then
        navsays enter >/dev/null; sleep 0.8; wtype zz; sleep 0.4; now=$(ipc bar navKey none)
        [[ "$now" == *typing*'field="zz"'* ]]; check "the fonts' list: typing in its search" $?
        wtype -k Escape; sleep 1; now=$(navsays)
        [ "$now" = "$row" ]; check "…Esc closes it, back on the font's row ($now)" $?
        next=$(ipc bar navKey tab); [[ "$next" != *field=* ]]; check "…its search gone" $?
    else echo "  no font row (fonts of your own): not tried"; fi
fi
exit $bad
