# Shared helpers for the ostrobar test tools. Source it:  . "$(dirname "$0")/lib.sh"
SHELL_DIR="$HOME/.config/quickshell/ostrobar"
TOOLS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# every IPC call bounded (IPC_LIMIT seconds, default 20): a bar that doesn't answer fails the call in
# seconds, with a FAIL line, instead of a test that waits for ever (2026-12-12: a stuck bar held a
# test for 10 minutes before anything showed)
IPC_LIMIT=${IPC_LIMIT:-20}
ipc() {
    timeout "$IPC_LIMIT" qs -p "$SHELL_DIR" ipc call "$@"; local r=$?
    [ $r = 124 ] && echo "FAIL the bar didn't answer in ${IPC_LIMIT} s: ipc $*" >&2
    return $r
}

# The bar's keyboard navigation as a test drives it (ipc bar navKey; keys: tab backtab up down left
# right enter esc space …). One copy for every test; each stops at once when the bar doesn't answer.
# navsays [KEY]: press KEY (default none: stay) → what a screen reader hears where it is now
navsays() { local o; o=$(ipc bar navKey "${1:-none}") || return 1; o="${o##* says }"; o="${o#\"}"; echo "${o%\"}"; }
# navto TEXT [KEY] [TRIES]: press KEY (default tab) until the stop's words start with TEXT
navto() {
    local o
    for _ in $(seq 1 "${3:-60}"); do
        o=$(navsays "${2:-tab}") || { echo "  no stop \"$1\" (the bar didn't answer)"; return 1; }
        [[ "$o" == "$1"* ]] && return 0
    done
    echo "  no stop \"$1\""; return 1
}
# navon TEXT [KEY] [TRIES]: the same, a stop that says exactly TEXT
navon() {
    local o
    for _ in $(seq 1 "${3:-60}"); do
        o=$(navsays "${2:-tab}") || { echo "  no stop \"$1\" (the bar didn't answer)"; return 1; }
        [ "$o" = "$1" ] && return 0
    done
    echo "  no stop \"$1\""; return 1
}
log() { qs log -p "$SHELL_DIR" 2>&1; }

# how many times the config has loaded so far; wait_reload <count before> waits for a new one
loads() { log | grep -c "Configuration Loaded"; }
wait_reload() { for _ in $(seq 1 40); do [ "$(loads)" -gt "$1" ] && return 0; sleep 0.3; done; echo "no reload seen" >&2; return 1; }

# warnings and errors logged after line <n> of the log (lines that are always there filtered out)
warnings_since() { log | tail -n +"$(( $1 + 1 ))" | grep "WARN\|ERROR" | grep -v "textinput\|pipewire\|portal\|socket\|artwork"; }
log_lines() { log | wc -l; }

# a full restart (needed after renaming a singleton's properties; notifications come back from history)
# Not `qs kill`: Quickshell 0.3.2 can crash while exiting, and its crash handler then starts it again
# *without* the config path, as the default ~/.config/quickshell/shell.qml (a second bar). SIGKILL
# skips the handler; the instance's children (notification helper, rmpc…) go with it.
restart() { stop_bar; start_bar "$@"; }
# (apart: what a stopped bar would write, its state files, can be put back in between)
stop_bar() {
    local pid
    for pid in $(qs list --all 2>/dev/null | awk -v want="$SHELL_DIR/shell.qml" '/Process ID/ { p = $3 } /Config path/ { if ($3 == want) print p }'); do
        pkill -9 -P "$pid" 2>/dev/null; kill -9 "$pid" 2>/dev/null
    done
    sleep 1
}
# through Hyprland, so it has Hyprland's environment (QT_QPA_PLATFORMTHEME …), as at login
# start_bar VAR=value …: with these set too (QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 for accessibility_tree.py)
start_bar() { hyprctl eval "hl.exec_cmd(\"${*:+env $* }qs -p $SHELL_DIR\")" >/dev/null; sleep 4; }

# the pointer: warp (only enter/leave reach the bar) and glide (real motion, for hover inside it)
warp() { hyprctl dispatch "hl.dsp.cursor.move({x = $1, y = $2})" >/dev/null; }
glide() { timeout 30 python3 -I "$TOOLS/glide.py" "$@"; }
pointer() { hyprctl cursorpos; }

# pill <name> [screen] [n]: "x y" of the middle of the n-th (from 0) pill with that name
pill() { ipc bar pills | python3 -I -c '
import json, sys
t, scr, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
s = [s for s in json.load(sys.stdin) if s["type"] == t and (scr == "" or s["screen"] == scr)]
if len(s) <= n: sys.exit(f"no pill {t} #{n}" + (f" on {scr}" if scr else ""))
s = s[n]; print(s["x"] + s["width"] // 2, s["y"] + s["height"] // 2)' "$1" "${2:-$(main_screen)}" "${3:-0}"; }

# steady_pill <name> [screen] [n]: as pill, once it has stayed put for a second (10 s at most): a bar
# just moved or rebuilt lets pills give way for a few seconds, and the others move meanwhile
steady_pill() {
    local last="" now="" same=0
    for _ in $(seq 1 40); do
        now=$(pill "$@") || return 1
        if [ "$now" = "$last" ]; then same=$(( same + 1 )); [ $same -ge 4 ] && break; else same=0; fi
        last=$now; sleep 0.25
    done
    echo "$now"
}

# hover <name> [screen]: glide onto a pill from just below it (real motion), so it opens
# (from just below it; on a bottom bar, from just above)
hover() {
    read -r x y < <(pill "$1" "${2:-}") || return 1
    local from=$(( y + 17 ))
    [ "$(bar_edge "${2:-$(main_screen)}")" = bottom ] && from=$(( y - 17 ))
    warp "$x" "$from"; sleep 0.2; glide "$x" "$y"
}

# bar_edge <screen>: where its bar is, "top" or "bottom" (from where its pills sit on the screen)
bar_edge() {
    local x y w h; read -r x y w h < <(screen_geom "$1")
    ipc bar pills | python3 -I -c '
import json, sys
scr, sy, sh = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
ys = [p["y"] - sy for p in json.load(sys.stdin) if p["screen"] == scr]
print("bottom" if ys and min(ys) > sh / 2 else "top")' "$1" "$y" "$h"; }

# the monitor geometry: main_screen (the one at 0,0, else the first), screen_geom <name> → "x y w h"
main_screen() { hyprctl -j monitors | python3 -I -c 'import json,sys; m=json.load(sys.stdin); print(next((x["name"] for x in m if x["x"]==0 and x["y"]==0), m[0]["name"]))'; }
screen_geom() { hyprctl -j monitors | python3 -I -c 'import json,sys; m=[x for x in json.load(sys.stdin) if x["name"]==sys.argv[1]][0]; print(m["x"], m["y"], int(m["width"]/m["scale"]), int(m["height"]/m["scale"]))' "$1"; }

# somewhere to rest the pointer so cards close: the middle of the main screen
# (its own x y w h: a test's own x and y stay as they were)
rest() { local x y w h; read -r x y w h < <(screen_geom "$(main_screen)"); warp $(( x + w / 2 )) $(( y + h / 2 )); }

# standin on | off SCRIPT: a pill's script (its path in the bar, e.g. pills/weather/scripts/weather.py) with
# its network calls made up (tests/standin.py: which scripts, what they answer, 1.5 s each), never a
# real service. on: the real one kept beside it as .<name>-real.py, the stand-in written over it (in
# place: same name, so its processes look the same); off: the real one put back.
standin() {
    local f="$SHELL_DIR/$2"
    local real
    real="$(dirname "$f")/.$(basename "$f" .py)-real.py"
    if [ "$1" = on ]; then
        grep -q OSTROBAR-STANDIN "$f" || cp "$f" "$real"       # (on twice: the real one stays kept)
        cat "$TOOLS/standin.py" > "$f"
    elif [ -f "$real" ]; then
        cat "$real" > "$f" && rm -f "$real" "$(dirname "$f")"/__pycache__/."$(basename "$f" .py)"-real.*.pyc
    fi
}

# dummy_departures on | off: the departures pill on a made-up board (tests/departures_dummy.py, as the
# provider "dummy"), never a real provider's service: their rates are limited, and a test round makes
# many calls (SL answered "429 Too Many Requests"). on: the provider's file put in, the pill set to it
# with its stop (config.json and the pill's state file copied first: the stop is kept there); off: the
# bar stopped, both put back, the file taken out, the bar started again.
dummy_departures() {
    local prov="$SHELL_DIR/pills/departures/scripts/providers/dummy.py"
    local cfg="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json" keep=/tmp/ostrobar-dummy-departures
    local state
    state=$(ls -t "${XDG_STATE_HOME:-$HOME/.local/state}"/quickshell/by-shell/*/departures.json 2>/dev/null | head -1)
    if [ "$1" = on ]; then
        # a bar just started is still settling (its notices at 5 s): a card opened then closed under a test
        local up
        for _ in $(seq 1 15); do
            up=$(ps -o etimes= -p "$(pgrep -n -f "^qs -p $SHELL_DIR")" 2>/dev/null | tr -d ' ')
            [ "${up:-0}" -ge 10 ] && break; sleep 1
        done
        [ -d "$keep" ] || { mkdir -p "$keep"; cp "$cfg" "$keep/config.json"; [ -n "$state" ] && cp "$state" "$keep/state.json"; echo "$state" > "$keep/state-path"; }
        cp "$TOOLS/departures_dummy.py" "$prov"
        python3 -I - "$SHELL_DIR/elements/scripts" "$cfg" <<'PY'
import sys
sys.path.insert(0, sys.argv[1])
import configtext
p = sys.argv[2]
text = open(p).read()
open(p, "w").write(configtext.set_pill(text, "departures", {"provider": "dummy",
    "stop": {"provider": "dummy", "id": "1", "tripId": "1", "name": "Teststopp"}}))
PY
        sleep 4
    elif [ -d "$keep" ]; then
        stop_bar
        cat "$keep/config.json" > "$cfg"
        state=$(cat "$keep/state-path")
        [ -f "$keep/state.json" ] && [ -n "$state" ] && cat "$keep/state.json" > "$state"
        rm -f "$prov"; rm -rf "${keep:?}"
        start_bar
    fi
}
