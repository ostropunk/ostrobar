# In the test VM (a Hyprland session, with grim, ydotool and this repository built): . tests/vm/probe.sh
# A home of its own, so nobody's files are touched. Every wait has an end.
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SHOTS=${SHOTS:-/tmp/shots}; T=$(mktemp -d); mkdir -p "$SHOTS" "$T/config/ostrobar" "$T/state"
export XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
CONFIG=$T/config/ostrobar/config.json; LOG=$T/log; BAD=0
BIN=${BIN:-$REPO/target/release/ostrobar}
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: \"$2\", not \"$3\""; BAD=$((BAD + 1)); fi; }
# soon COMMAND WANTED [TENTHS]: what it says once it is that, or in the end
soon() { for _ in $(seq "${3:-60}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
config() { cat >"$CONFIG"; }
# (the pointer may be where the test before left it: on a tab)
begin() { pkill -x qs; pkill -x ostrobar; point 900 600; sleep 0.3; : >"$LOG"; "$BIN" >>"$LOG" 2>&1 & BAR=$!; disown; sleep 2; kill -0 $BAR || { cat "$LOG"; exit 1; }; }
pill() { pgrep -x ostrobar-exampl || echo "(none)"; }
end() { kill $BAR 2>/dev/null; for _ in $(seq 40); do kill -0 $BAR 2>/dev/null || return 0; sleep 0.1; done; echo "it didn't end"; kill -9 $BAR; }
layers() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar'; }
# (what a side bar keeps for itself)
width() { timeout 5 hyprctl monitors -j | python3 -c 'import json, sys; print(max(m["reserved"][0] for m in json.load(sys.stdin)))'; }
pills() { pgrep -xc ostrobar-exampl; }       # (a process's name is cut at 15)
# (Hyprland's jump sends no wl_pointer.frame, so GTK doesn't see it: the last pixel is a real movement)
point() { timeout 5 hyprctl dispatch "hl.dsp.cursor.move({x = $(($1 - 1)), y = $2})" >/dev/null; timeout 5 ydotool mousemove -x 1 -y 0 >/dev/null; sleep 0.2; }
click() { point $1 $2; timeout 5 ydotool click ${3:-0xC0} >/dev/null; sleep 0.4; }
screen() { timeout 5 hyprctl output create headless $1 >/dev/null; sleep 0.5
    timeout 5 hyprctl eval "hl.monitor({output=\"$1\", mode=\"$2\", position=\"$3\", scale=${4:-1}})" >/dev/null; sleep 0.7; }
noscreen() { timeout 5 hyprctl output remove $1 >/dev/null; sleep 0.7; }
shot() { timeout 10 grim -o "$1" "$SHOTS/$2.png"; }

# ── the bar's commands, the keyboard, and what it's on ──
ESC=1 TAB=15 ENTER=28 SHIFT=42 SPACE=57 UP=103 LEFT=105 RIGHT=106 DOWN=108
o() { timeout "${WAIT:-20}" "$BIN" "$@" 2>&1; }
# key CODE…: one after the other; 42+15: held together; PAUSE: seconds between them
key() { for k in "$@"; do case $k in *+*) ydotool key ${k%+*}:1 ${k#*+}:1 ${k#*+}:0 ${k%+*}:0 ;; *) ydotool key $k:1 $k:0 ;; esac; sleep "${PAUSE:-0.12}"; done; sleep 0.4; }
# after begin: what the keyboard comes to goes into $T/focus, as a screen reader is told it
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
listen() { point 600 600; sleep 0.5; kill $LISTENS 2>/dev/null; python3 "$REPO/tests/vm/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5; }
on() { grep -av "^said: " "$T/focus" | tail -1; }
# what was announced, since the last time this was asked
announced() { grep -a "^said: " "$T/focus" | tail -n +$(($(cat "$T/said_n" 2>/dev/null || echo 0) + 1)) | cut -c7- | paste -sd';'; grep -ac "^said: " "$T/focus" >"$T/said_n"; }
# to PATTERN: with Tab, at most TABS times; a test of its own. (A button is used with Space, a field is typed in after Enter.)
to() { n=0; until [[ "$(on)" == $1 ]] || [ $((n += 1)) -gt ${TABS:-30} ]; do key $TAB; done; [[ "$(on)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(on)"; BAD=$((BAD + 1)); }; }
# reach TEXT [KEY]: the first that has it, with that key; says what it came to
reach() { n=0; until on | grep -q "$1" || [ $((n += 1)) -gt 30 ]; do key ${2:-$DOWN}; done; on; }
open() { o bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
# says KEY: what the user's config has for it
says() { python3 - "$CONFIG" "$1" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2])))
P
}
