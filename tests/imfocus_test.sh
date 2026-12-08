#!/usr/bin/env bash
# A card opened by a keybind with an input method on (no focus grab then) and the pointer over a
# window: it stays open (Hyprland gave the keyboard back to the window under the pointer once the bar
# stopped holding it, and the card closed), Esc still closes it. Where the bar runs with QT_IM_MODULE(S)
# set and kitty to open (else: skipped); the capture pill on the bar.
#     tests/imfocus_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
pid=$(pgrep -f "^qs -p" | head -1)
tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | grep -q '^QT_IM_MODULES\?=.' || { echo "skip: the bar runs without an input method"; exit 0; }
command -v kitty >/dev/null || { echo "skip: no kitty to put under the pointer"; exit 0; }
grep -q '"capture"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the capture pill isn't on the bar"; exit 0; }
is_open() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='capture' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
setsid -f kitty --class ostrobar-imfocus >/dev/null 2>&1
put_back() { is_open && ipc capture toggle >/dev/null; pkill -f -- "--class ostrobar-imfocus"; rest; }
trap put_back EXIT
for _ in $(seq 1 20); do hyprctl -j activewindow | grep -q ostrobar-imfocus && break; sleep 0.3; done
read -r x y w h < <(screen_geom "$(main_screen)")
warp $(( x + w * 3 / 4 )) $(( y + h * 3 / 4 ))      # over the window, away from where the card opens
ipc capture toggle >/dev/null
sleep 1.5                                          # past the moment the bar holds the keyboard
check "opened by a keybind over a window: still open" "is_open"
wtype -k Escape; sleep 0.8
check "Esc closes it" "! is_open"
exit $bad
