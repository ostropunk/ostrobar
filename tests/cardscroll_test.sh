#!/usr/bin/env bash
# A card taller than the screen scrolls: the capture card's last button (Send to) is reached with ↓
# and is on the screen when it's there; and ↓ pressed quickly right after the keyboard navigation
# starts on a pinned card isn't thrown back to its first button. Where the bar runs (the VM), with
# the capture pill on the bar (else: skipped). Puts back the last-shot record it changes.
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
put_back() { nav_off; is_open && ipc capture toggle >/dev/null; if [ $had = 1 ]; then cat "$keep" > "$rec"; else rm -f "$rec"; fi; rm -rf "$dir" "$keep"; }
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
exit $bad
