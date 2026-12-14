#!/usr/bin/env bash
# ⚙ → Theme's wallpaper and pointer, by the keyboard. The wallpaper: with none of yours the page says
# the theme's picture shows (its credit), or a gradient for a theme without one; yours for this theme (config.json "wallpaper" "pictures") shows as yours, is the
# one shown (the wallpaper link), and Restore default takes it out again. The pointer (themeApps
# "cursor" turned on for the test): an installed cursor theme picked in the drop-down is written
# ("cursorTheme") and ostrobar-cursor inherits it as it is; Restore default takes it out, the coloured
# one back. config.json put back. Needs hyprpaper and magick (else: skipped).
#     tests/themelook_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
command -v hyprpaper >/dev/null && command -v magick >/dev/null || { echo "skip: needs hyprpaper and magick"; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1" "${@:2}"; }
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
link="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/theme/wallpaper"
stable="${XDG_DATA_HOME:-$HOME/.local/share}/icons/ostrobar-cursor/index.theme"
mine=$(mktemp --suffix=.png); magick -size 320x200 xc:'#336699' "$mine"
put_back() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; cat "$keep" > "$C"; rm -f "$keep" "$mine"; sleep 3; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
open_sec() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings section theme >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4; }
stops() { for _ in $(seq 1 40); do navsays tab; done | awk '!seen[$0]++'; }
member() { python3 -I - "$SHELL_DIR/elements/scripts" "$C" "$@" <<'PY'
import json, sys
sys.path.insert(0, sys.argv[1])
import configtext
p = sys.argv[2]
text = configtext.set_member(open(p).read(), sys.argv[3], sys.argv[4], json.loads(sys.argv[5]))
open(p, "w").write(text)
PY
}
restore=$(say settings.restore_default); pointer=$(say settings.pointer)

# ── the wallpaper ──
open_sec
s=$(stops)
# (the theme's picture: the text up to its credit, as the language writes it)
theirs=$(say settings.wall_the_theme_s credit=CREDIT licence=L); theirs=${theirs%%CREDIT*}
grep -qF -e "$(say settings.wall_gradient)" -e "$theirs" <<<"$s"; check "none of yours: the page says the theme's picture (or a gradient) shows" $?
grep -qF "$restore" <<<"$s"; [ $? = 1 ]; check "…and has no Restore default" $?
theme=$(python3 -I -c 'import json,sys; sys.path.insert(0, sys.argv[1]); import configtext; print(configtext.merged(open(sys.argv[2]).read())["theme"])' "$SHELL_DIR/elements/scripts" "$C")
member wallpaper pictures "{\"$theme\": \"$mine\"}"; sleep 3
open_sec
s=$(stops)
grep -qF "$(say settings.wall_yours_theme path="$mine")" <<<"$s"; check "yours for this theme: the page says so" $?
[ "$(readlink -f "$link")" = "$mine" ]; check "…and it's the one shown" $?
open_sec; navto "$(say settings.wallpaper): $restore" && { navsays enter >/dev/null; sleep 3; }
! grep -q "$mine" "$C"; check "Restore default: yours taken out of config.json" $?
[ "$(readlink -f "$link")" != "$mine" ]; check "…and the wallpaper is the theme's again ($(readlink -f "$link"))" $?

# ── the pointer ──
member themeApps cursor true; sleep 4
open_sec
navto "$pointer: " || exit 1
navsays enter >/dev/null; sleep 0.5
for _ in $(seq 1 10); do [[ "$(navsays)" == Adwaita* ]] && break; navsays tab >/dev/null; done
navsays enter >/dev/null; sleep 3
grep -q '"cursorTheme": *"Adwaita"' "$C"; check "a cursor theme picked: written (cursorTheme)" $?
grep -q "^Inherits=Adwaita$" "$stable"; check "…and ostrobar-cursor inherits it as it is" $?
open_sec; navto "$pointer: $restore" && { navsays enter >/dev/null; sleep 4; }
! grep -q '"cursorTheme"' "$C"; check "Restore default: cursorTheme taken out" $?
grep -q "^Inherits=ostrobar-cursor-" "$stable"; check "…and the coloured one is back" $?
exit $bad
