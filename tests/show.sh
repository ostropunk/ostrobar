# bash tests/show.sh SCREEN WORKSPACE [SECONDS]: the bar with test pills on a desktop in use, to look at and try with the
# mouse. Under the bar that's there, in a home of its own; no room taken, and never the keyboard.
HERE=$(cd "$(dirname "$0")/.." && pwd); SCREEN=$1 SPACE=$2 TRY=${3:-180}
[ -n "$SPACE" ] || { echo "bash tests/show.sh SCREEN WORKSPACE [SECONDS]"; exit 2; }
(cd "$HERE" && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || exit 1
T=$(mktemp -d); OWN=${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar; BIN=$HERE/target/release/ostrobar-rs
go() { timeout 5 hyprctl dispatch "hl.dsp.focus({ $1 })" >/dev/null; }
of() { hyprctl monitors -j | python3 -c "import json, sys; print($1)"; }
was=$(of "next(m['activeWorkspace']['id'] for m in json.load(sys.stdin) if m['name'] == '$SCREEN')")
before=$(of "next(m['name'] for m in json.load(sys.stdin) if m['focused'])")
trap 'kill $BAR 2>/dev/null; sleep 2.5; go "monitor = \"$SCREEN\""; go "workspace = $was"; go "monitor = \"$before\""; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills" "$T/state"; cp -r "$HERE"/tests/vm/{recorded,simple,grid} "$T/config/ostrobar/pills/"
[ -d "$OWN/themes" ] && cp -rL "$OWN/themes" "$T/config/ostrobar/"
python3 - "$OWN/config.json" "$HERE/python" "$T/config/ostrobar/config.json" "$SCREEN" "$(of "' '.join(m['name'] for m in json.load(sys.stdin))")" <<'P'
import json, os, sys
sys.path.insert(0, sys.argv[2])
from ostrobar import loads
own = loads(open(sys.argv[1]).read()) if os.path.exists(sys.argv[1]) else {}
config = {k: own[k] for k in ("theme", "language", "look", "fonts", "dateTime", "contrast") if k in own}
config["bar"] = {"left": ["example", {"a": [{"recorded": {"play": p}} for p in ("list", "drawing", "fields")]}], "center": ["grid"], "right": ["pythonExample", "simple", "nopill"]}
config["monitors"] = {name: False for name in sys.argv[5].split() if name != sys.argv[4]}
json.dump(config, open(sys.argv[3], "w"))
P
go "monitor = \"$SCREEN\""; go "workspace = $SPACE"
export HEARD=$T/heard RECORDINGS=$HERE/recordings/trial; : >"$HEARD"
OSTROBAR_GUEST=1 GDK_DEBUG=frames XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state "$BIN" >"$T/log" 2>&1 & BAR=$!
sleep 3; kill -0 $BAR 2>/dev/null || { echo "it didn't start"; tail "$T/log"; exit 1; }
costs() { awk -v w="$1" '/^Pss:/{p=$2} /^Pss_Anon:/{a=$2} END{printf "%s: memory %.0f MB (its own %.0f)", w, p/1024, a/1024}' /proc/$BAR/smaps_rollup
    nvidia-smi 2>/dev/null | awk -v pid=$BAR '$5 == pid {printf ", graphics memory %s", $(NF-1)}'; echo; }
busy() { local a b; a=$(awk '{print $14+$15}' /proc/$BAR/stat); sleep 5; b=$(awk '{print $14+$15}' /proc/$BAR/stat); echo "$1: $(((b - a) * 2)) ms of processor a second"; }
costs "closed"; busy "at rest"
notify-send -a ostrobar -t 8000 "The new bar" "Right under your own, on $SCREEN. It shows its cards by itself first."
for round in 1 2 3; do for i in "recorded" "recorded 2" "recorded 3"; do echo "@@@ $round $i" >>"$T/log"; "$BIN" recorded peek $i; sleep 2; done; "$BIN" recorded close recorded 3; sleep 1; done; echo "@@@ yours" >>"$T/log"
costs "after its cards"
notify-send -a ostrobar -t 10000 "Your turn" "Point and click for $((TRY / 60)) minutes. Typing is off."
for _ in $(seq $((TRY / 5))); do sleep 5; kill -0 $BAR 2>/dev/null || { echo "it ended by itself"; break; }; done
costs "after yours"; busy "at rest"
grep -vE "frame|interval|^\s" "$T/log" | grep -vE "^@@@|^info" | sort | uniq -c | head -20
cp "$T/log" "${LOG:-/tmp/ostrobar-shots/show.log}"
notify-send -a ostrobar -t 5000 "The new bar" "Done: back to workspace $was."
