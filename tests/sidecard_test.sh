#!/usr/bin/env bash
# A card beside a side bar sits beside it, at its own pill (PillBox.beside): in the bar's first and
# middle sections its top is the pill's top (it grows down), in the last section its bottom is the
# pill's bottom (it grows up); a card that would reach past the screen's end rests against it at its
# own size; it's beside the bar, not over it. On a left and a right bar, each pill opened with the
# keyboard (navTo + Enter). Where the bar runs (the VM), with the launcher and ⏻ on the bar (else:
# skipped); mail, if on the bar, for a tall card. config.json put back after; screenshots in /tmp/shots.
#     tests/sidecard_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
put_back() { nav_off; rest; [ -f "$keep" ] && { cat "$keep" > "$C"; rm -f "$keep"; }; }
pills=$(ipc bar pills 2>/dev/null)
for t in launcher power; do grep -q "\"$t\"" <<<"$pills" || { rm -f "$keep"; echo "skip: no $t on the bar"; exit 0; }; done
trap put_back EXIT
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
set_cfg() {
    python3 - "$C" "$1" <<'PY'
import json, re, sys
p = sys.argv[1]; d = json.loads(re.sub(r"^\s*//.*$", "", open(p).read(), flags=re.M))
exec(sys.argv[2])
open(p, "w").write(json.dumps(d, indent=4, ensure_ascii=False) + "\n")
PY
    sleep 3
}
# where <type> is and its open card: "pillTop pillBottom pillX pillRight cardTop cardBottom cardX cardRight"
# ("" while it's not open)
placed() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == sys.argv[1] and p.get("open")]
if s:
    p = s[0]; o = p["open"]
    print(p["y"], p["y"] + p["height"], p["x"], p["x"] + p["width"], o["y"], o["y"] + o["height"], o["x"], o["x"] + o["width"])' "$1"; }
# opened <type>: opens it with the keyboard, then placed once it's open and grown
opened() {
    nav_off; ipc bar navTo "$1" >/dev/null; ipc bar navKey enter >/dev/null
    for _ in $(seq 1 12); do sleep 0.25; [ -n "$(placed "$1")" ] && break; done
    sleep 0.5      # (the frame grows to its place)
    placed "$1"
}
closed() { ipc bar navKey esc >/dev/null; ipc bar navKey esc >/dev/null; nav_off; sleep 0.5; }
near() { local d=$(( $1 - $2 )); [ ${d#-} -le 2 ]; }

lines=$(log_lines)
read -r sx sy sw sh < <(screen_geom "$(main_screen)")
mkdir -p /tmp/shots
for edge in left right; do
    set_cfg "d['barEdge'] = '$edge'; d['barWidth'] = 'compact'"
    rest; steady_pill launcher >/dev/null
    read -r pt pb px pr ct cb cx cr < <(opened launcher)
    echo "     $edge: launcher pill $pt-$pb, card $ct-$cb (x $cx-$cr)"
    check "$edge bar, first section: the launcher's card starts at its pill's top" "[ -n \"${ct:-}\" ] && near ${ct:-0} ${pt:-99}"
    if [ $edge = left ]; then
        check "…beside the bar, not over it" "[ ${cx:-0} -ge ${pr:-99} ]"
    else
        check "…beside the bar, not over it" "[ ${cr:-99999} -le ${px:-0} ]"
    fi
    grim /tmp/shots/sidecard-$edge-launcher.png
    closed
    read -r pt pb px pr ct cb cx cr < <(opened power)
    echo "     $edge: ⏻ pill $pt-$pb, card $ct-$cb"
    check "$edge bar, last section: ⏻'s card ends at its pill's bottom" "[ -n \"${cb:-}\" ] && near ${cb:-0} ${pb:-99}"
    grim /tmp/shots/sidecard-$edge-power.png
    closed
    if grep -q '"mail"' <<<"$pills"; then
        read -r pt pb px pr ct cb cx cr < <(opened mail)
        echo "     $edge: mail pill $pt-$pb, card $ct-$cb"
        check "$edge bar: mail's tall card stays on the screen" "[ -n \"${ct:-}\" ] && [ ${ct:-0} -ge $sy ] && [ ${cb:-99999} -le $(( sy + sh )) ]"
        closed
    fi
done
new=$(warnings_since "$lines" | grep -v "Could not load icon")
check "no new warnings" "[ -z \"\$new\" ]"
[ -n "$new" ] && echo "$new" | head -5
exit $bad
