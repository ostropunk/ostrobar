#!/usr/bin/env bash
# A card taller than the screen scrolls: the capture card's last button (Send to) is reached with ↓
# and is on the screen when it's there; and ↓ pressed quickly right after the keyboard navigation
# starts on a pinned card isn't thrown back to its first button. Then cards that grow with what's
# there: the sound card with 14 apps playing (silence, pw-play) and the workspaces card with 20
# windows (kitty) end on the screen, their last row too. Where the bar runs (the VM), with the
# capture pill on the bar (else: skipped; sound and workspaces each skipped without their pill or
# tool). Puts back the last-shot record it changes and closes what it opened.
#     tests/cardscroll_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"capture"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the capture pill isn't on the bar"; exit 0; }
is_open() { ipc bar pills | python3 -c "import json,sys; sys.exit(0 if any(p['type']=='capture' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
wait_for() { for _ in $(seq 1 10); do eval "$1" && return 0; sleep 0.5; done; return 1; }
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
rec=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot
keep=$(mktemp); had=0; [ -f "$rec" ] && { cp "$rec" "$keep"; had=1; }
dir=$(mktemp -d)
put_back() { nav_off; is_open && ipc capture toggle >/dev/null; pkill -f "pw-play.*$dir" ; pkill -f "kitty --class ostrobar-cardscroll"; if [ $had = 1 ]; then cat "$keep" > "$rec"; else rm -f "$rec"; fi; rm -rf "$dir" "$keep"; }
trap put_back EXIT
mkdir -p "${rec%/*}"
# a last shot, so the card has its picture and Send to at the end
magick -size 64x40 xc:'#6a8' "$dir/shot.png"
printf '%s\n' "$dir/shot.png" > "$rec"
screen_h=$(hyprctl monitors -j | python3 -c "import json,sys; print(next(m['height'] for m in json.load(sys.stdin) if m['focused']))")

nav_off
is_open || ipc capture toggle >/dev/null
check "the card opens (capture toggle)" "wait_for is_open"
sleep 1
case "$(ipc bar nav)" in "on "*capture) ;; *) echo "FAIL the navigation starts on the capture pill"; exit 1 ;; esac
# three ↓ at once (before the card's own "into the card" a moment later), then that moment
ipc bar navKey down >/dev/null; ipc bar navKey down >/dev/null; third=$(ipc bar navKey down)
sleep 0.8
now=$(ipc bar navKey none)
check "quick ↓ stays where it went ($third)" '[ "${now#* says}" = "${third#* says}" ]'

# ↓ to the end: the last stop is on the screen
last=""; for _ in $(seq 1 40); do at=$(ipc bar navKey down); [ "$at" = "$last" ] && break; last=$at; done
check "the last stop is Send to (${last:0:110})" 'grep -q "#[0-9]* says .*png" <<<"$last"'
bottom=$(sed -nE 's/.*button@-?[0-9]+,(-?[0-9]+) [0-9]+x([0-9]+).*/\1 \2/p' <<<"$last" | awk '{print $1 + $2}')
check "it's on the screen (bottom ${bottom:-?} of $screen_h)" '[ -n "$bottom" ] && [ "$bottom" -le "$screen_h" ]'
nav_off; ipc capture toggle >/dev/null

# a card that grows with its rows: pinned, it ends on the screen, and so does its last stop
fits() {   # fits PILL
    local t=$1 open at last="" bottom
    nav_off; ipc bar navTo "$t" >/dev/null; ipc bar navKey enter >/dev/null
    # (open, and grown to its size: 20 windows' card takes a moment; at most ~5 s)
    open=""; for _ in $(seq 1 10); do
        sleep 0.5
        now=$(ipc bar pills | python3 -I -c "import json,sys; o=[p['open'] for p in json.load(sys.stdin) if p['type']==sys.argv[1] and p.get('open')]; print(o[0]['y'] + o[0]['height'] if o else '')" "$t")
        [ -n "$now" ] && [ "$now" = "$open" ] && break
        open=$now
    done
    check "the $t card ends on the screen (bottom ${open:-not open} of $screen_h)" '[ -n "$open" ] && [ "$open" -le "$screen_h" ]'
    for _ in $(seq 1 40); do at=$(ipc bar navKey down); [ "$at" = "$last" ] && break; last=$at; done
    bottom=$(sed -nE 's/.*button@-?[0-9]+,(-?[0-9]+) [0-9]+x([0-9]+).*/\1 \2/p' <<<"$last" | awk '{print $1 + $2}')
    check "its last stop is on the screen (bottom ${bottom:-?}: ${last:0:80})" '[ -n "$bottom" ] && [ "$bottom" -le "$open" ]'
    nav_off
}
if grep -q '"sound"' <<<"$(ipc bar pills)" && command -v pw-play >/dev/null; then
    python3 -I -c "import wave,sys; w=wave.open(sys.argv[1],'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(bytes(2*8000*120)); w.close()" "$dir/quiet.wav"
    for _ in $(seq 1 14); do setsid -f pw-play "$dir/quiet.wav" >/dev/null 2>&1; done
    sleep 2; fits sound
    pkill -f "pw-play.*$dir"
else echo "skip: sound (no sound pill or pw-play)"; fi
# (the first workspaces pill is the one navTo finds: only when that's the workspace windows open on)
# (its tab shows a glyph: what it says, "Workspace 1, shown", names it)
nav_off; first=$(ipc bar navTo workspaces); [ "${first#no }" = "$first" ] && first=$(ipc bar navKey none); nav_off
active=$(hyprctl -j activeworkspace | python3 -I -c "import json,sys; print(json.load(sys.stdin)['id'])")
if grep -qE "says \"[^\"]*\b$active\b" <<<"$first" && command -v kitty >/dev/null; then
    for _ in $(seq 1 20); do setsid -f kitty --class ostrobar-cardscroll >/dev/null 2>&1; done
    for _ in $(seq 1 20); do [ "$(hyprctl -j clients | grep -c '"class": "ostrobar-cardscroll"')" -ge 20 ] && break; sleep 0.5; done
    sleep 3; fits workspaces     # (the windows still coming in take the focus: the navigation goes off)
    pkill -f "kitty --class ostrobar-cardscroll"
else echo "skip: workspaces (its first pill isn't the active workspace, or no kitty)"; fi
exit $bad
