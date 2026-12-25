# bash tests/show.sh SCREEN WORKSPACE [SECONDS] [mine | alone]: shows a bar with test pills on your own desktop, so that you
# can look at it and try it with the mouse. It is placed under your own bar and has a home folder of its own. It takes no space from windows, and
# never takes the keyboard.
# "mine" shows your own layout. The pills in LEFT_OUT are left out, because they use accounts or devices, or can only be on one bar. An open card
# gets the keyboard.
# "alone" is the same, but closes your own bar meanwhile, so that Signal, the phone, the calendar and the notifications can be shown too. Your bar
# is started again no matter how this ends.
REPO=$(cd "$(dirname "$0")/.." && pwd); SCREEN=$1 WORKSPACE=$2 TRIAL_SECONDS=${3:-180} PILLS_CHOICE=${4:-}
LEFT_OUT="mail signal phone calendar notification power"; GUEST=${PILLS_CHOICE:+keys}
[ "$PILLS_CHOICE" != alone ] || { LEFT_OUT="mail power"; GUEST=alone; }
[ -n "$WORKSPACE" ] || { echo "bash tests/show.sh SCREEN WORKSPACE [SECONDS] [mine | alone]"; exit 2; }
(cd "$REPO" && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || exit 1
T=$(mktemp -d); OWN=${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar; BIN=$REPO/target/release/ostrobar
focus() { timeout 5 hyprctl dispatch "hl.dsp.focus({ $1 })" >/dev/null; }
monitors_value() { hyprctl monitors -j | python3 -c "import json, sys; print($1)"; }
workspace_before=$(monitors_value "next(m['activeWorkspace']['id'] for m in json.load(sys.stdin) if m['name'] == '$SCREEN')")
screen_before=$(monitors_value "next(m['name'] for m in json.load(sys.stdin) if m['focused'])")
trap 'kill $BAR 2>/dev/null; sleep 2.5; focus "monitor = \"$SCREEN\""; focus "workspace = $workspace_before"; focus "monitor = \"$screen_before\""; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills" "$T/state"; cp -r "$REPO"/tests/vm/{recorded,simple,grid} "$T/config/ostrobar/pills/"
# The test bar can read the user's keyring, but not change anything in it.
[ -z "$PILLS_CHOICE" ] || { mkdir "$T/bin"; printf '#!/bin/sh\n[ "$1" = lookup ] && exec %s "$@"\nexit 1\n' "$(command -v secret-tool)" >"$T/bin/secret-tool"
    # An app that is opened from the test bar must get the user's own settings, and not those of the test. Such a start can be told from
    # the bar's start of a pill because it has a description.
    cat >"$T/bin/systemd-run" <<R
#!/bin/sh
case "\$*" in *--description=*) unset OSTROBAR_GUEST GDK_DEBUG; export PATH="$PATH" XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}" XDG_STATE_HOME="${XDG_STATE_HOME:-$HOME/.local/state}" ;; esac
exec $(command -v systemd-run) "\$@"
R
    chmod +x "$T"/bin/*; PATH=$T/bin:$PATH
    # Programs that the pills use, such as khal, get the user's settings.
    for its in "${OWN%/*}"/*; do [ "$its" = "$OWN" ] || ln -s "$its" "$T/config/"; done
    cp -rL "$OWN"/pills/* "$T/config/ostrobar/pills/" 2>/dev/null; }
[ -d "$OWN/themes" ] && cp -rL "$OWN/themes" "$T/config/ostrobar/"
python3 - "$OWN/config.json" "$REPO/python" "$T/config/ostrobar/config.json" "$SCREEN" "$(monitors_value "' '.join(m['name'] for m in json.load(sys.stdin))")" "$PILLS_CHOICE" "$LEFT_OUT" <<'P' || exit 1
import json, os, sys
sys.path.insert(0, sys.argv[2])
from ostrobar import loads
own = loads(open(sys.argv[1]).read()) if os.path.exists(sys.argv[1]) else {}
config = {k: own[k] for k in ("theme", "language", "look", "fonts", "dateTime", "contrast") if k in own}
config["bar"] = {"left": ["example", {"a": [{"recorded": {"play": p}} for p in ("list", "drawing", "fields")]}], "center": ["grid"], "right": ["pythonExample", "simple", "nopill"]}
if sys.argv[6]:
    left_out = sys.argv[7].split()

    def kept_entry(entry):
        """Returns the entry without the pills that are left out, or None if nothing is left of it."""
        if isinstance(entry, list):
            return [one for one in map(kept_entry, entry) if one is not None] or None
        if isinstance(entry, dict):
            # This is a pill with its settings, or a box of pills.
            return {k: v for k, v in ((k, kept_entry(v) if isinstance(v, list) else v) for k, v in entry.items() if k not in left_out) if v is not None} or None
        return None if entry in left_out else entry

    config["bar"] = {k: (kept_entry(v) or []) if isinstance(v, list) else v for k, v in own["bar"].items()}
    config.update({k: own[k] for k in ("home", "location", "cursorColor", "keyboardPeek") if k in own})
config["monitors"] = {name: False for name in sys.argv[5].split() if name != sys.argv[4]}
json.dump(config, open(sys.argv[3], "w"))
P
if [ "$PILLS_CHOICE" = alone ]; then
    other_bar_pid() { hyprctl layers | sed -n 's/.*namespace: ostrobar, pid: //p' | head -1; }
    OTHER=$(other_bar_pid); [ -n "$OTHER" ] || { echo "there's no other bar to close"; exit 1; }
    AGAIN=$(tr '\0' ' ' <"/proc/$OTHER/cmdline"); echo "closed meanwhile: $AGAIN"
    # This runs on its own, so that your bar comes back even if this script is killed.
    setsid bash -c "while kill -0 $$ 2>/dev/null; do sleep 0.5; done; kill -0 $OTHER 2>/dev/null || hyprctl dispatch 'hl.dsp.exec_cmd(\"${AGAIN% }\")'" >/dev/null 2>&1 </dev/null &
    kill "$OTHER"; for _ in $(seq 50); do kill -0 "$OTHER" 2>/dev/null || break; sleep 0.1; done
    kill -0 "$OTHER" 2>/dev/null && { echo "the other bar doesn't close"; exit 1; }
fi
focus "monitor = \"$SCREEN\""; focus "workspace = $WORKSPACE"
export MESSAGE_LOG=$T/heard RECORDINGS=$REPO/recordings/trial; : >"$MESSAGE_LOG"
OSTROBAR_GUEST=$GUEST GDK_DEBUG=frames XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state "$BIN" >"$T/log" 2>&1 & BAR=$!
sleep 3; kill -0 $BAR 2>/dev/null || { echo "it didn't start"; tail "$T/log"; exit 1; }
print_memory() { awk -v w="$1" '/^Pss:/{p=$2} /^Pss_Anon:/{a=$2} END{printf "%s: memory %.0f MB (its own %.0f)", w, p/1024, a/1024}' /proc/$BAR/smaps_rollup
    nvidia-smi 2>/dev/null | awk -v pid=$BAR '$5 == pid {printf ", graphics memory %s", $(NF-1)}'; echo; }
print_processor_use() { local a b; a=$(awk '{print $14+$15}' /proc/$BAR/stat); sleep 5; b=$(awk '{print $14+$15}' /proc/$BAR/stat); echo "$1: $(((b - a) * 2)) ms of processor a second"; }
print_memory "closed"; print_processor_use "at rest"
notify-send -a ostrobar -t 8000 "The new bar" "$([ "$PILLS_CHOICE" = alone ] && echo "Instead of your own" || echo "Right under your own"), on $SCREEN. $([ -n "$PILLS_CHOICE" ] || echo "It shows its cards by itself first.")"
[ -n "$PILLS_CHOICE" ] || for round in 1 2 3; do for i in "recorded" "recorded 2" "recorded 3"; do echo "@@@ $round $i" >>"$T/log"; "$BIN" recorded peek $i; sleep 2; done; "$BIN" recorded close recorded 3; sleep 1; done
echo "@@@ yours" >>"$T/log"
[ -n "$PILLS_CHOICE" ] || print_memory "after its cards"
notify-send -a ostrobar -t 10000 "Your turn" "Point and click for $((TRIAL_SECONDS / 60)) minutes.$([ -n "$PILLS_CHOICE" ] || echo " Typing is off.")"
for _ in $(seq $((TRIAL_SECONDS / 5))); do sleep 5; kill -0 $BAR 2>/dev/null || { echo "it ended by itself"; break; }; done
print_memory "after yours"; print_processor_use "at rest"
grep -vE "frame|interval|^\s" "$T/log" | grep -vE "^@@@|^info" | sort | uniq -c | head -20
cp "$T/log" "${LOG:-/tmp/ostrobar-shots/show.log}"
notify-send -a ostrobar -t 5000 "The new bar" "Done: back to workspace $workspace_before."
