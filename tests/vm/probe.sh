# Helpers for the tests in this folder: `. tests/vm/probe.sh`. They need the test VM, with a Hyprland session, grim, ydotool and
# this repository built. The bar gets a home folder of its own, so that nobody's files are touched. Every wait has a limit.
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SHOTS=${SHOTS:-/tmp/shots}; T=$(mktemp -d); mkdir -p "$SHOTS" "$T/config/ostrobar" "$T/state"
export XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
CONFIG=$T/config/ostrobar/config.json; LOG=$T/log; BAD=0
BIN=${BIN:-$REPO/target/release/ostrobar}
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: \"$2\", not \"$3\""; BAD=$((BAD + 1)); fi; }
# soon COMMAND WANTED [TENTHS]: runs COMMAND until it prints WANTED or the time is up, and prints what it said last
soon() { for _ in $(seq "${3:-80}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
config() { cat >"$CONFIG"; }
# The previous test may have left the pointer on a tab, so move it away before the bar starts.
begin() { pkill -x qs; pkill -x ostrobar; point 900 600; sleep 0.3; : >"$LOG"; "$BIN" >>"$LOG" 2>&1 & BAR=$!; disown; sleep 2; kill -0 $BAR || { cat "$LOG"; exit 1; }; }
pill() { pgrep -x ostrobar-exampl || echo "(none)"; }
end() { kill $BAR 2>/dev/null; for _ in $(seq 40); do kill -0 $BAR 2>/dev/null || return 0; sleep 0.1; done; echo "it didn't end"; kill -9 $BAR; }
layers() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar'; }
# The space that a side bar takes from the screen.
width() { timeout 5 hyprctl monitors -j | python3 -c 'import json, sys; print(max(m["reserved"][0] for m in json.load(sys.stdin)))'; }
pills() { pgrep -xc ostrobar-exampl; }       # Linux cuts a process's name after 15 characters.
# When Hyprland moves the pointer by itself, it sends no wl_pointer.frame, so GTK doesn't notice. The last pixel is therefore a real movement.
point() { timeout 5 hyprctl dispatch "hl.dsp.cursor.move({x = $(($1 - 1)), y = $2})" >/dev/null; timeout 5 ydotool mousemove -x 1 -y 0 >/dev/null; sleep 0.2; }
click() { point $1 $2; timeout 5 ydotool click ${3:-0xC0} >/dev/null; sleep 0.4; }
screen() { timeout 5 hyprctl output create headless $1 >/dev/null; sleep 0.5
    timeout 5 hyprctl eval "hl.monitor({output=\"$1\", mode=\"$2\", position=\"$3\", scale=${4:-1}})" >/dev/null; sleep 0.7; }
noscreen() { timeout 5 hyprctl output remove $1 >/dev/null; sleep 0.7; }
shot() { timeout 10 grim -o "$1" "$SHOTS/$2.png"; }

# ── the bar's commands, the keyboard, and where it is ──
ESC=1 TAB=15 ENTER=28 SHIFT=42 SPACE=57 UP=103 LEFT=105 RIGHT=106 DOWN=108
o() { timeout "${WAIT:-20}" "$BIN" "$@" 2>&1; }
# key CODE…: presses keys one after the other. 42+15 holds the first while pressing the second. PAUSE is the seconds between them
key() { for k in "$@"; do case $k in *+*) ydotool key ${k%+*}:1 ${k#*+}:1 ${k#*+}:0 ${k%+*}:0 ;; *) ydotool key $k:1 $k:0 ;; esac; sleep "${PAUSE:-0.12}"; done; sleep 0.4; }
# Run it after begin. It writes to $T/focus what a screen reader is told each time the keyboard moves
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
listen() { point 600 600; sleep 0.5; kill $LISTENS 2>/dev/null; python3 "$REPO/tests/vm/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5; }
on() { grep -av "^said: \|^more: " "$T/focus" | tail -1; }
# What is said after the name of where the keyboard is
more() { grep -av "^said: " "$T/focus" | tail -1 | grep -a "^more: " | cut -c7-; }
# What has been announced since the last time this was called
announced() { grep -a "^said: " "$T/focus" | tail -n +$(($(cat "$T/said_n" 2>/dev/null || echo 0) + 1)) | cut -c7- | paste -sd';'; grep -ac "^said: " "$T/focus" >"$T/said_n"; }
# to PATTERN: presses Tab until the keyboard is there, at most TABS times, and counts as a test. Use a button with Space. Press Enter in a field before typing
to() { n=0; until [[ "$(on)" == $1 ]] || [ $((n += 1)) -gt ${TABS:-30} ]; do key $TAB; done; [[ "$(on)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(on)"; BAD=$((BAD + 1)); }; }
# reach TEXT [KEY]: presses KEY until the keyboard is on something with TEXT in it, and prints what that is called
reach() { n=0; until on | grep -q "$1" || [ $((n += 1)) -gt 30 ]; do key ${2:-$DOWN}; done; on; }
open() { o bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
# says KEY: prints what the user's config has for KEY
says() { python3 - "$CONFIG" "$1" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2])))
P
}
