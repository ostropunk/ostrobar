# bash tests/vm/timer.sh: the clock and its timer: shown, used, ringing, and ringing without the bar. It sets the machine's
# clock an hour ahead for a moment, and back.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
units() { systemctl --user list-units --all --plain --no-legend 'ostrobar-rs-timer.*' | awk '$1 ~ /timer$/ && $4 == "waiting" || $1 ~ /service$/ && $3 != "inactive" { print $1, $4 }' | paste -sd';'; }
trap 'end; kill $LISTENS $PLAYERS 2>/dev/null; systemctl --user stop ostrobar-rs-timer.timer ostrobar-rs-timer.service 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
open() { o bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
said() { paste -sd';' "$1"; : >"$1"; }
to() { n=0; until [[ "$(on)" == $1 ]] || [ $((n += 1)) -gt 25 ]; do key $TAB; done; [[ "$(on)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(on)"; BAD=$((BAD + 1)); }; }
kept() { cat "$T/state/ostrobar-rs/pills/clock/timer.json"; }
# one that has N seconds left, as if the bar had been started again
left() { mkdir -p "$T/state/ostrobar-rs/pills/clock"; echo "{\"set\":300,\"state\":{\"running\":{\"ends\":$(($(date +%s%3N) + $1 * 1000))}}}" >"$T/state/ostrobar-rs/pills/clock/timer.json"; }
ESC=1 TAB=15 SPACE=57
# (stand-ins: what would be heard and seen)
mkdir "$T/bin"; : >"$T/notes"; : >"$T/played"; : >"$T/music"
printf '#!/bin/sh\nshift 7; echo "$*" >>"%s/notes"\n' "$T" >"$T/bin/notify-send"
printf '#!/bin/sh\necho on >>"%s/played"; trap "echo off >>%s/played; exit" TERM; sleep 2 & wait\n' "$T" "$T" >"$T/bin/pw-play"; chmod +x "$T"/bin/*
WAS=$PATH; export PATH=$T/bin:$PATH
for p in "one Playing" "two Paused" "playerctld Playing"; do python3 "$(dirname "$0")/player.py" $p "$T/music" & PLAYERS="$PLAYERS $!"; done
config <<<'{ "language": "en", "bar": { "left": ["example"], "center": ["clock"], "right": [{ "clock": { "dateTime": { "clock": "12h" } } }] } }'
[ $(date +%S) -gt 50 ] && sleep 11
begin; point 600 600; sleep 0.5; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5
at() { o bar pills | python3 -c "import json, sys; p = [p for p in json.load(sys.stdin) if p['pill'] == 'clock'][$1]; print(round(p['$2']))"; }
X=$(($(at 0 x) + 20))

echo "== the time"
shot Virtual-1 closed; o bar navTo clock; sleep 0.5; ok "as the clock has it" "$(on)" "button: Clock: $(date +%H:%M)"; key $ESC
W=$(at 0 width); ok "nothing kept, no unit" "$(units)" ""

echo "== used with the keyboard"
o bar navTo clock; sleep 0.4; key $SPACE; ok "it starts at Start" "$(on)" "button: Start"; shot Virtual-1 ready
key $SPACE; sleep 1.2; ok "running, and the keyboard's where it was" "$(o clock timer state) $(on)" "running button: Start"; ok "a unit for the same end" "$(units)" "ostrobar-rs-timer.timer waiting"; shot Virtual-1 running
ok "it's kept" "$(kept | grep -c running)" 1; key $SPACE; sleep 1; ok "paused: no unit" "$(o clock timer state) $(units)" "paused "; shot Virtual-1 paused
to "button: 5 minutes more"; key $SPACE; to "toggle button: 10 minutes"; key $SPACE; ok "a set time" "$(o clock timer state) $(kept)" 'stopped {"set":600,"state":"ready"}'; shot Virtual-1 ten
to "label: Timer 10:00"; key $ESC $ESC; point 600 600

echo "== with the mouse"
click $X 17; sleep 0.6; ok "a click opens it" "$(open)" '"open":"full"'; CX=$(($(at 0 x) + W / 2))
point $((CX - 30)) 104; ydotool mousemove -w -x 0 -y 1; sleep 0.4; a=$(kept); ydotool mousemove -w -x 0 -y -1; sleep 0.4; ok "the wheel over the minutes: up, down" "$a $(kept)" '{"set":660,"state":"ready"} {"set":600,"state":"ready"}'; shot Virtual-1 wheel
point $((CX + 30)) 104; ydotool mousemove -w -x 0 -y 1; sleep 0.4; ok "over the seconds" "$(kept)" '{"set":601,"state":"ready"}'
click $X 17; sleep 0.5; ok "and closes it" "$(open)" ""; point 600 600

echo "== by commands"
ok "started" "$(o clock timer start 10)" running; W1=$(at 0 width); sleep 3; ok "as wide from second to second" "$(at 0 width)" "$W1"
ok "paused and on" "$(o clock timer toggle) $(o clock timer toggle) $(o clock timer setRunning false) $(o clock timer setRunning true) $(o clock timer reset)" "paused running paused running stopped"
o clock timer start 100 >/dev/null; ok "too long: not 0" "$?" 1; o clock timer; sleep 0.5; ok "opened" "$(open)" '"open":"full"'; o clock timer; sleep 0.5; ok "and closed" "$(open)" ""
a=$(awk '{print $14+$15}' /proc/$(pgrep -x ostrobar-clock)/stat); sleep 5; b=$(awk '{print $14+$15}' /proc/$(pgrep -x ostrobar-clock)/stat); ok "at rest it does nothing" "$((b - a))" 0

echo "== ringing"
end; left 6; begin; ok "a restart keeps it" "$(o clock timer state)" running; sleep 5.5; ok "it rings: its panel opens" "$(open)" '"open":"full"'; shot Virtual-1 rings
ok "said once" "$(said "$T/notes")" "Timer finished 05:00 timer is done"; ok "what played is silent, the rest left alone" "$(said "$T/music")" "one Pause"; ok "a sound" "$(head -1 "$T/played")" on
ok "the keyboard's on Stop" "$(on)" "button: Stop"; key $SPACE; sleep 0.5; ok "stopped, and closed" "$(o clock timer state) $(open)" "stopped "; ok "what played goes on" "$(said "$T/music")" "one Play"; ok "the sound's cut" "$(tail -1 "$T/played") $(pgrep -fc "$T/bin/pw-play")" "off 0"
ok "its unit hasn't rung it too" "$(units)" ""
again() { end; left 4; begin; sleep 3; ok "it rings" "$(open)" '"open":"full"'; said "$T/notes" >/dev/null; said "$T/music" >/dev/null; }
again; to "button: restart"; key $SPACE; sleep 0.5; ok "↻: on with the same time" "$(o clock timer state) $(kept | grep -o '"set":300') $(open)" 'running "set":300 '; o clock timer reset >/dev/null
again; key $ESC; sleep 0.4; ok "Esc closes, and it rings on" "$(open) $(pgrep -fc "$T/bin/pw-play" | sed 's/[1-9]/on/')" " on"; shot Virtual-1 rings-closed; click $X 17; sleep 0.8; ok "a click on the time silences it" "$(open) $(pgrep -fc "$T/bin/pw-play") $(said "$T/music")" " 0 one Play"; point 600 600
again; click $X 17; sleep 0.8; ok "so does one while it's open" "$(open) $(pgrep -fc "$T/bin/pw-play")" " 0"; point 600 600
end; left 5; begin; point $X 17; sleep 0.5; point 600 600; sleep 4; ok "hovered before it rings: it rings all the same" "$(open) $(pgrep -fc "$T/bin/pw-play" | sed 's/[1-9]/on/')" '"open":"full" on'; key $SPACE
end; left 6; begin; click $X 17; point 600 600; sleep 5; ok "and with its panel open" "$(open) $(pgrep -fc "$T/bin/pw-play" | sed 's/[1-9]/on/')" '"open":"full" on'; o clock timer reset >/dev/null; sleep 0.4; ok "a command silences it too" "$(pgrep -fc "$T/bin/pw-play")" 0; key $ESC
point $X 17; sleep 0.4; point 600 600; sleep 0.4; o clock timer; sleep 0.5; ok "hovered, a command still opens it" "$(open)" '"open":"full"'; key $ESC
again; sleep 61; ok "nobody there: after a minute it's silent, and so is the music" "$(open) $(pgrep -fc "$T/bin/pw-play") $(said "$T/music")" " 0 "

echo "== the clock is set"
o clock timer start 30 >/dev/null; sleep 1; sudo date -s '+1 hour' >/dev/null; sleep 1.2; ok "it rings at once" "$(open)" '"open":"full"'; o bar nav >/dev/null; sudo date -s '-1 hour' >/dev/null; sleep 0.5; key $ESC; click $X 17; point 600 600; sleep 0.6
o bar navTo clock; sleep 0.5; ok "and back it shows the time" "$(on | cut -d: -f2-)" " Clock: $(date +%H:%M)"; key $ESC

echo "== without the bar"
export PATH=$WAS; o clock timer reset >/dev/null; o clock timer start 1 >/dev/null; sleep 1; end; ok "the bar's gone, its unit is there" "$(units)" "ostrobar-rs-timer.timer waiting"
sleep 61; ok "and rings" "$(units) $(pgrep -f 'pw-play /usr' | wc -l | sed 's/[1-9]/on/')" "ostrobar-rs-timer.service running on"
begin; sleep 1; ok "the bar's back: it's at rest" "$(o clock timer state)" stopped; systemctl --user stop ostrobar-rs-timer.service; sleep 0.5; ok "nothing left" "$(pgrep -f 'pw-play /usr' | wc -l)" 0
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0
grep -E "WARN|warn|CRITICAL|panick|error|clock" "$LOG" | cut -c1-160 | sort | uniq -c | head -8
echo "$BAD failed"
