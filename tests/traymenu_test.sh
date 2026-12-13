#!/usr/bin/env bash
# A tray app's menu in the bar's own card (pills/tray): a stand-in tray app (tests/tray_dummy.py: "Open",
# a line, "Options" ▸ "Notify" ✓, "_Quit") on the bar. With the keyboard: its icon, Enter, the card lists
# the entries (mnemonics gone: "Quit"); Enter on Options shows the submenu (Notify), Esc steps
# back to the menu, Esc again closes it; Enter on Notify reaches the app ("clicked Notify") and closes
# the card. With the mouse: a left click is the app's action ("activate"), no card; a right click opens
# the card, on a top bar and a right one (ydotool, if there). An app without a menu: Enter is its
# action. No new warnings. Where the bar runs (the
# VM), with the tray on the bar (else: skipped). config.json put back after; screenshots in /tmp/shots.
#     tests/traymenu_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
out=$(mktemp); app=""
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
put_back() { nav_off; rest; [ -n "$app" ] && kill "$app" 2>/dev/null; rm -f "$out"; [ -f "$keep" ] && { cat "$keep" > "$C"; rm -f "$keep"; }; }
grep -q '"tray"' <<<"$(cat "$C")" || grep -q '"tray"' <<<"$(ipc bar pills 2>/dev/null)" || { rm -f "$keep" "$out"; echo "skip: no tray on the bar"; exit 0; }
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
trays() { ipc bar pills | python3 -I -c 'import json, sys; print(sum(p["type"] == "tray" for p in json.load(sys.stdin)))'; }
open_tray() { ipc bar pills | python3 -I -c 'import json, sys; print(sum(p["type"] == "tray" and bool(p.get("open")) for p in json.load(sys.stdin)))'; }
heard() { for _ in $(seq 1 12); do grep -qx "$1" "$out" && return 0; sleep 0.25; done; return 1; }
# onto the stand-in's icon with the keyboard: the tray's first icon, then along the bar until it's said
onto_app() {
    nav_off; ipc bar navTo tray >/dev/null
    local o; o=$(navsays)
    for _ in $(seq 1 12); do [[ "$o" == "Tray test"* ]] && return 0; o=$(navsays right); done
    echo "  the stand-in's icon wasn't found with the keyboard (last: $o)"; return 1
}

lines=$(log_lines)
set_cfg "d['barEdge'] = 'top'"
before=$(trays)
python3 -I "$TOOLS/tray_dummy.py" "Tray test" > "$out" 2>/dev/null & app=$!
heard ready || echo "  (the stand-in didn't start)"
for _ in $(seq 1 20); do [ "$(trays)" -gt "$before" ] && break; sleep 0.25; done
check "the stand-in's icon is on the bar" "[ \"\$(trays)\" -gt $before ]"

onto_app
ipc bar navKey enter >/dev/null; sleep 1
check "Enter on it: its card opens" "[ \"\$(open_tray)\" = 1 ]"
stops=$(ipc bar navAudit)
check "…its entries, the mnemonic gone: Open, Options, Quit" "grep -q '^Open' <<<\"\$stops\" && grep -q '^Options' <<<\"\$stops\" && grep -q '^Quit' <<<\"\$stops\""
mkdir -p /tmp/shots; grim /tmp/shots/traymenu-card.png
navto Options down 8 >/dev/null; ipc bar navKey enter >/dev/null; sleep 0.6
stops=$(ipc bar navAudit)
check "Enter on Options: its submenu (Notify, no Quit)" "grep -q 'Notify' <<<\"\$stops\" && ! grep -q '^Quit' <<<\"\$stops\""
grim /tmp/shots/traymenu-submenu.png
ipc bar navKey esc >/dev/null; sleep 0.4
check "Esc: back to the menu" "grep -q '^Quit' <<<\"\$(ipc bar navAudit)\" && [ \"\$(open_tray)\" = 1 ]"
ipc bar navKey esc >/dev/null; sleep 0.6
check "Esc again: closed" "[ \"\$(open_tray)\" = 0 ]"
nav_off

onto_app
ipc bar navKey enter >/dev/null; sleep 0.8
navto Options down 8 >/dev/null; ipc bar navKey enter >/dev/null; sleep 0.5
navto Notify down 8 >/dev/null; ipc bar navKey enter >/dev/null
check "Enter on Notify: the app hears it" "heard 'clicked Notify'"
sleep 0.5
check "…and the card closes" "[ \"\$(open_tray)\" = 0 ]"
nav_off

# the mouse: the stand-in's icon, found by its name
mine() { ipc bar pills | python3 -I -c '
import json, sys
s = [p for p in json.load(sys.stdin) if p["type"] == "tray"]
print(next((i for i, p in enumerate(s) if p.get("name") == "Tray test"), -1))'; }
# (ax ay: lib.sh's rest reads the screen into x and y)
n=$(mine); read -r ax ay < <(steady_pill tray "" "$n")
rest; sleep 0.3; glide "$ax" "$ay"; sleep 0.3; glide --click "$ax" "$ay"
check "a left click: the app's action, no card" "heard activate && [ \"\$(open_tray)\" = 0 ]"
if command -v ydotool >/dev/null && [ -S /tmp/ydotool.sock ]; then
    for edge in top right; do
        [ $edge = right ] && { set_cfg "d['barEdge'] = 'right'; d['barWidth'] = 'compact'"; rest; }
        n=$(mine); read -r ax ay < <(steady_pill tray "" "$n")
        glide "$ax" "$ay"; sleep 0.3
        YDOTOOL_SOCKET=/tmp/ydotool.sock timeout 5 ydotool click 0xC1 >/dev/null; sleep 1
        check "$edge bar: a right click opens its card" "[ \"\$(open_tray)\" = 1 ]"
        grim /tmp/shots/traymenu-$edge.png
        ipc bar navKey esc >/dev/null; rest; sleep 0.5
    done
else
    echo "     (no ydotool: the right click isn't tried)"
fi
# an app without a menu: Enter on its icon is its action, no card
set_cfg "d['barEdge'] = 'top'"
kill "$app" 2>/dev/null; wait "$app" 2>/dev/null; : > "$out"
python3 -I "$TOOLS/tray_dummy.py" "Tray test" --no-menu > "$out" 2>/dev/null & app=$!
heard ready; sleep 1.5
onto_app && { ipc bar navKey enter >/dev/null; sleep 0.8; }
check "no menu: Enter is the app's action, no card" "heard activate && [ \"\$(open_tray)\" = 0 ]"
nav_off
new=$(warnings_since "$lines" | grep -v "Could not load icon")
check "no new warnings" "[ -z \"\$new\" ]"
[ -n "$new" ] && echo "$new" | head -5
exit $bad
