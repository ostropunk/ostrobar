#!/usr/bin/env bash
# Share's Wallpaper (bar.wallpaper, elements/Share.qml): a picture sent there becomes the wallpaper of
# the theme on now. A picture as the capture card's last shot; the card opened (capture toggle), its
# "Send to…" row's Wallpaper chosen with the keyboard → config.json wallpaper.pictures[theme] is that
# picture, the others untouched, and it's the one shown (theming/apply.py's link, hyprpaper). Also:
# `share targets picture` lists it. Where the bar runs (the VM), with the capture pill on the bar and
# the wallpaper following the theme (else: skipped). config.json, the last-shot record put back.
#     tests/sharewallpaper_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"capture"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the capture pill isn't on the bar"; exit 0; }
ipc share targets picture | grep -q "^bar.wallpaper" || { echo "skip: no Wallpaper among the picture takers (the wallpaper doesn't follow the theme?)"; ipc share targets picture; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1" "${@:2}"; }
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"
rec=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot
link=${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/theme/wallpaper
is_open() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='capture' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
keep=$(mktemp); cp "$C" "$keep"; had=0; rkeep=$(mktemp); [ -f "$rec" ] && { cp "$rec" "$rkeep"; had=1; }
dir=$(mktemp -d)
put_back() {
    [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null
    is_open && ipc capture toggle >/dev/null
    if [ $had = 1 ]; then cat "$rkeep" > "$rec"; else rm -f "$rec"; fi
    cat "$keep" > "$C"; sleep 3; rm -rf "$dir" "$keep" "$rkeep"
}
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
pics() { python3 -I -c 'import json,sys; sys.path.insert(0, sys.argv[1]); import configtext; d = configtext.merged(open(sys.argv[2]).read()); print(json.dumps((d.get("wallpaper") or {}).get("pictures") or {}, sort_keys=True)); print(d["theme"])' "$SHELL_DIR/elements/scripts" "$C"; }
{ read -r before; read -r theme; } < <(pics)

shot="$dir/wall test.png"
magick -size 320x200 gradient:'#358'-'#c84' "$shot"
mkdir -p "${rec%/*}"; printf '%s\n' "$shot" > "$rec"; sleep 0.5
ipc capture toggle >/dev/null
for _ in $(seq 1 10); do is_open && break; sleep 0.5; done
is_open; check "the capture card opens with the picture" $?
sleep 1; ipc bar nav >/dev/null; sleep 0.5
want=$(say bar.send_to_2 parcel="wall test.png" label="$(say bar.wallpaper)")
navto "$want" tab 40 && { navsays enter >/dev/null; }
sleep 4
{ read -r after; read -r _; } < <(pics)
got=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1]).get(sys.argv[2], ""))' "$after" "$theme")
[ "$got" = "$shot" ]; check "Wallpaper chosen: config.json's picture for $theme is the shot" $?
python3 -I -c 'import json,sys; a, b = json.loads(sys.argv[1]), json.loads(sys.argv[2]); a.pop(sys.argv[3], None); b.pop(sys.argv[3], None); sys.exit(0 if a == b else 1)' "$before" "$after" "$theme"
check "…the other themes' pictures untouched" $?
[ "$(readlink -f "$link")" = "$shot" ]; check "…and it's the one shown (apply.py's link)" $?
if pgrep -x hyprpaper >/dev/null; then
    for _ in $(seq 1 10); do hyprctl hyprpaper listactive | grep -qF "$shot" && break; sleep 0.5; done
    hyprctl hyprpaper listactive | grep -qF "$shot"; check "…hyprpaper shows it" $?
else
    echo "     (hyprpaper isn't running: what it shows isn't checked)"
fi
exit $bad
