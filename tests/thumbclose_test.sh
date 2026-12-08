#!/usr/bin/env bash
# Windows closing right after the workspaces card's thumbnails were shown don't kill the bar: a
# picture asked of Hyprland for a window closing that moment ends the bar's Wayland connection
# ("invalid object", a Hyprland bug), so the card asks for no new pictures while windows come and go.
# 6 and 20 windows (kitty), closed at once as the card closes and while it's open. Where the bar runs
# (the VM), its first workspaces pill on the workspace the windows open on (else: skipped). Restarts
# the bar if it died, so the next tests have one.
#     tests/thumbclose_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
command -v kitty >/dev/null || { echo "skip: no kitty"; exit 0; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
# (its tab shows a glyph: what it says, "Workspace 1, shown", names it)
nav_off; first=$(ipc bar navTo workspaces); [ "${first#no }" = "$first" ] && first=$(ipc bar navKey none); nav_off
active=$(hyprctl -j activeworkspace | python3 -I -c "import json,sys; print(json.load(sys.stdin)['id'])")
grep -qE "says \"[^\"]*\b$active\b" <<<"$first" || { echo "skip: the first workspaces pill isn't the active workspace"; exit 0; }
bad=0
alive() { ipc bar pills >/dev/null 2>&1; }
trap 'pkill -f "kitty --class ostrobar-thumbclose"; alive || restart >/dev/null 2>&1' EXIT

round() {   # round N open|closing
    local n=$1 how=$2
    for _ in $(seq 1 "$n"); do setsid -f kitty --class ostrobar-thumbclose >/dev/null 2>&1; done
    for _ in $(seq 1 20); do [ "$(hyprctl -j clients | grep -c '"class": "ostrobar-thumbclose"')" -ge "$n" ] && break; sleep 0.5; done
    sleep 1.5
    ipc bar navTo workspaces >/dev/null; ipc bar navKey enter >/dev/null; sleep 2
    [ "$how" = closing ] && { ipc bar navKey esc >/dev/null; ipc bar navKey esc >/dev/null; nav_off; }
    pkill -f "kitty --class ostrobar-thumbclose"; sleep 3
    if alive; then echo "ok   $n windows closed, the card $how"
    else echo "FAIL $n windows closed, the card $how: the bar died"; bad=1; restart >/dev/null 2>&1; fi
    nav_off
}
round 6 closing
round 6 open
round 20 closing
round 20 open
exit $bad
