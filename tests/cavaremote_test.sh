#!/usr/bin/env bash
# The cava pill shows only while a player on THIS computer plays (pills/cava/players.js): a stand-in
# player (tests/mpris_dummy.py) named like KDE Connect's mirror of a phone's player plays → the pill
# stays hidden; the same named like a player here → it shows. cava is `optional` (it gives way first
# on a crowded bar, as on the test VM's 1280 px screen): for the run its entry gets "optional": false,
# so only "plays here" decides. config.json and the stand-ins put back after. Needs the cava pill on
# the bar and python's gi (else: skipped).
#     tests/cavaremote_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
python3 -c "from gi.repository import Gio" 2>/dev/null || { echo "skip: needs python-gobject"; exit 0; }
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
# cava's entry on the bar → { "cava": { "optional": false } } (not giving way for room); 1 when not on the bar
python3 - "$C" <<'PY' || { rm -f "$keep"; echo "skip: no cava pill on the bar"; exit 0; }
import json, re, sys
p = sys.argv[1]; d = json.loads(re.sub(r"^\s*//.*$", "", open(p).read(), flags=re.M)); found = []
def walk(x):
    if isinstance(x, list):
        for i, e in enumerate(x):
            if e == "cava": x[i] = {"cava": {"optional": False}}; found.append(1)
            elif isinstance(e, dict) and isinstance(e.get("cava"), dict): e["cava"]["optional"] = False; found.append(1)
            else: walk(e)
    elif isinstance(x, dict):
        for v in x.values(): walk(v)
walk(d.get("bar", {}))
if not found: sys.exit(1)
open(p, "w").write(json.dumps(d, indent=4, ensure_ascii=False) + "\n")
PY
sleep 2
pids=()
put_back() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; [ -f "$keep" ] && { cat "$keep" > "$C"; rm -f "$keep"; }; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
shown() { ipc bar pills 2>/dev/null | grep -q '"type": *"cava"'; }
# (waits for it to come or go: the bar sees a new player within a second or two)
becomes() { for _ in $(seq 1 20); do if shown; then [ "$1" = shown ] && return 0; else [ "$1" = hidden ] && return 0; fi; sleep 0.25; done; return 1; }

becomes hidden; check "nothing plays: the cava pill hidden" $?
python3 -I "$TOOLS/mpris_dummy.py" kdeconnect.mpris_ostrobartest Playing & pids+=($!)
sleep 2; ! shown; check "another device plays (KDE Connect's mirror): still hidden" $?
kill "${pids[0]}"; wait "${pids[0]}" 2>/dev/null
python3 -I "$TOOLS/mpris_dummy.py" ostrobartest Playing & pids+=($!)
becomes shown; check "a player here plays: the cava pill shows" $?
for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; pids=()
becomes hidden; check "it stops: hidden again" $?
exit $bad
