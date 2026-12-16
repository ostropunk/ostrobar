# In the test VM (a Hyprland session, with grim, ydotool and this repository built): . tests/vm/probe.sh
# A home of its own, so nobody's files are touched. Every wait has an end.
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SHOTS=${SHOTS:-/tmp/shots}; T=$(mktemp -d); mkdir -p "$SHOTS" "$T/config/ostrobar" "$T/state"
export XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
CONFIG=$T/config/ostrobar/config.json; LOG=$T/log; BAD=0
BIN=${BIN:-$REPO/target/release/ostrobar-rs}
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: \"$2\", not \"$3\""; BAD=$((BAD + 1)); fi; }
config() { cat >"$CONFIG"; }
begin() { pkill -x qs; pkill -x ostrobar-rs; sleep 0.3; "$BIN" >"$LOG" 2>&1 & BAR=$!; disown; sleep 2; kill -0 $BAR || { cat "$LOG"; exit 1; }; }
pill() { pgrep -x ostrobar-exampl || echo "(none)"; }
end() { kill $BAR 2>/dev/null; for _ in $(seq 40); do kill -0 $BAR 2>/dev/null || return 0; sleep 0.1; done; echo "it didn't end"; kill -9 $BAR; }
layers() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-rs'; }
width() { timeout 5 hyprctl layers | grep "namespace: ostrobar-rs" | head -1 | sed -E 's/.*xywh: [0-9-]+ [0-9-]+ ([0-9]+) .*/\1/'; }
pills() { pgrep -xc ostrobar-exampl; }       # (a process's name is cut at 15)
point() { timeout 5 hyprctl dispatch "hl.dsp.cursor.move({x = $1, y = $2})" >/dev/null; sleep 0.2; }
click() { point $1 $2; timeout 5 ydotool click ${3:-0xC0} >/dev/null; sleep 0.4; }
screen() { timeout 5 hyprctl output create headless $1 >/dev/null; sleep 0.5
    timeout 5 hyprctl eval "hl.monitor({output=\"$1\", mode=\"$2\", position=\"$3\", scale=${4:-1}})" >/dev/null; sleep 0.7; }
noscreen() { timeout 5 hyprctl output remove $1 >/dev/null; sleep 0.7; }
shot() { timeout 10 grim -o "$1" "$SHOTS/$2.png"; }
