#!/usr/bin/env bash
# The bar's Hyprland binds (keys.json "hyprland", keys.py, install.bar_binds): the bar's start put the
# part in keys.json (taken out first, with hyprland.lua as before the binds), a bind of the bar's in hyprland.lua giving its key (the launcher on `menu`); the
# binds file written. `ostrobar keys hyprland`, each question as its default: the line that loads the
# file added, the bar's binds in hyprland.lua commented out (moved), Hyprland loads it with no error,
# one bind per key (Print the bar's, with the capture script as its fallback). A real Super+B (ydotool) puts the keyboard on the bar; bar.nav moved to Super+N in
# keys.json: the bar rewrites the file and reloads Hyprland, Super+N does it, Super+B no more.
# hyprland.lua, keys.json and the binds file put back after. Where the bar runs with ydotoold under
# Hyprland (else: skipped).
#     tests/hyprbinds_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
C="${XDG_CONFIG_HOME:-$HOME/.config}"
H="$C/hypr/hyprland.lua"
K="$C/ostrobar/keys.json"
B="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/keys/hyprland.lua"
[ -f "$H" ] || { echo "skip: no hyprland.lua"; exit 0; }
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
keep=$(mktemp -d); cp "$H" "$keep/h"; cp "$K" "$keep/k" 2>/dev/null; cp "$B" "$keep/b" 2>/dev/null
nav_off() { [ "$(ipc bar navKey none)" = off ] || ipc bar nav >/dev/null; }
put_back() {
    nav_off
    cat "$keep/h" > "$H"                     # (in place: Hyprland's watcher, a stow link)
    [ -f "$keep/k" ] && cat "$keep/k" > "$K"
    if [ -f "$keep/b" ]; then cat "$keep/b" > "$B"; else rm -f "$B"; fi
    rm -rf "$keep"; sleep 1.5; timeout 5 hyprctl reload >/dev/null
}
trap put_back EXIT
# a Hyprland action's keys in keys.json (as text: the comments stay)
set_bind() {
    python3 -I - "$SHELL_DIR/elements/scripts" "$K" "$1" "$2" <<'PY'
import json, sys
sys.path.insert(0, sys.argv[1])
import configtext
p = sys.argv[2]
new = configtext.set_member(open(p).read(), "hyprland", sys.argv[3], json.loads(sys.argv[4]))
open(p, "w").write(new)
PY
}
# how many binds Hyprland has on a key (modmask 64: Super)
binds_on() { timeout 5 hyprctl binds -j | python3 -I -c 'import json, sys
print(sum(1 for b in json.load(sys.stdin) if b["modmask"] == int(sys.argv[1]) and b["key"].lower() == sys.argv[2].lower() and not b["submap"]))' "$1" "$2"; }
# Super + a key, for real (Linux key codes: Super 125, B 48, N 49)
super() { ydotool key 125:1 "$1:1" "$1:0" 125:0 >/dev/null; sleep 0.8; }
keys_json() { python3 -I -c 'import json, sys; sys.path.insert(0, sys.argv[1]); import needs
print(json.dumps(needs.loads(open(sys.argv[2]).read()).get("hyprland")))' "$SHELL_DIR/elements/scripts" "$K"; }
# from hyprland.lua as it was before the bar's binds (moved in an earlier run, or by the installer):
# the line out, the binds it commented out back; Hyprland reloads by itself, the bar syncs after
python3 -I -c 'import re, sys
p = sys.argv[1]
t = open(p).read()
t = re.sub(r"\n-- the bar.s Hyprland binds[^\n]*\n(?=pcall\(dofile[^\n]*ostrobar/keys/hyprland\.lua)", "\n", t)
t = re.sub(r"^pcall\(dofile[^\n]*ostrobar/keys/hyprland\.lua\"\)\n", "", t, flags=re.M)
t = re.sub(r"^-- (hl\.bind\(.*?)   -- \(ostrobar: in keys\.json \"hyprland\" now, [\w.]+\)$", r"\1", t, flags=re.M)
open(p, "w").write(t)' "$H"
# …and keys.json without its "hyprland" part (an earlier run's, or the bar's own from before): made
# again by the bar's sync, the launcher's key mirrored from hyprland.lua then
python3 -I -c 'import sys; sys.path.insert(0, sys.argv[1]); import configtext
p = sys.argv[2]; t = open(p).read(); open(p, "w").write(configtext.without_key(t, "hyprland"))' "$SHELL_DIR/elements/scripts" "$K"
sleep 4
errors_before=$(timeout 5 hyprctl configerrors)

h=$(keys_json)
[[ "$h" == *'"bar.nav": ["Super+b"]'* ]]; check "keys.json has the bar's binds (bar.nav: Super+b): $h" $?
if grep -q 'local menu.*ipc call launcher toggle' "$H"; then
    [[ "$h" == *'"launcher.toggle": ["Super+r"]'* ]]; check "…the launcher's key mirrored from hyprland.lua (menu on Super+R)" $?
fi
[ -f "$B" ] && grep -q 'hl.bind("SUPER + B", hl.dsp.exec_cmd(bar .. "bar nav"))' "$B"; check "the binds file written, Super+B in it" $?
music_lines=$(grep -c '^hl.bind("XF86Audio.*ipc call music' "$H")

out=$(yes '' | head -40 | timeout 30 "$SHELL_DIR/commands/ostrobar" keys hyprland 2>&1)
grep -q '^pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")' "$H"; check "ostrobar keys hyprland: the line added" $?
[ "$(grep -c '^-- hl.bind("XF86Audio.*(ostrobar: in keys.json' "$H")" = "$music_lines" ]
check "…the bar's media binds there commented out ($music_lines)" $?
sleep 2
[ "$(timeout 5 hyprctl configerrors)" = "$errors_before" ]; check "Hyprland loads it with no new error" $?
[ "$(binds_on 64 B)" = 1 ]; check "Super+B: one bind (the bar's file's)" $?
[ "$(binds_on 0 XF86AudioPlay)" = 1 ]; check "XF86AudioPlay: one bind, not two" $?
grep -q 'hl.bind("XF86AudioPlay", hl.dsp.exec_cmd(bar .. "music playPause"), { locked = true })' "$B"; check "…now in the bar's file (locked)" $?
if grep -q '"capture"' <<<"$(ipc bar pills)"; then
    [ "$(binds_on 0 Print)" = 1 ]; check "Print: one bind" $?
    grep -q 'hl.bind("Print", hl.dsp.exec_cmd(bar .. "capture shot area" .. " || sh " .. dir .. "/pills/capture/scripts/capture.sh shot area"))' "$B"
    check "…the bar's, with the capture script when the bar doesn't answer" $?
fi

rest; nav_off; super 48
[ "$(ipc bar navKey none)" != off ]; check "a real Super+B: the keyboard on the bar" $?
nav_off

set_bind bar.nav '["Super+n"]'
for _ in $(seq 1 20); do grep -q '"SUPER + N"' "$B" && break; sleep 0.5; done
grep -q '"SUPER + N"' "$B" && ! grep -q '"SUPER + B"' "$B"; check "bar.nav moved to Super+N: the file follows" $?
sleep 1.5
[ "$(binds_on 64 N)" = 1 ] && [ "$(binds_on 64 B)" = 0 ]; check "…Hyprland reloaded: Super+N bound, Super+B free" $?
super 48
[ "$(ipc bar navKey none)" = off ]; check "…a real Super+B does nothing" $?
nav_off; super 49
[ "$(ipc bar navKey none)" != off ]; check "…a real Super+N: the keyboard on the bar" $?
nav_off
exit $bad
