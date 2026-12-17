# bash tests/vm/alarms.sh: the clock's alarms: made, changed, ringing, snoozed, missed, sent by other pills, and ringing without
# the bar.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png; . "$(dirname "$0")/ringing.sh"
trap 'end; kill $LISTENS $PLAYERS 2>/dev/null; nounits; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{giver,taker} "$T/config/ostrobar/pills/"; export HEARD=$T/heard; : >"$HEARD"
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
to() { n=0; until [[ "$(on)" == $1 ]] || [ $((n += 1)) -gt 30 ]; do key $TAB; done; [[ "$(on)" == $1 ]] && echo "ok   to $1" || { echo "FAIL to $1: $(on)"; BAD=$((BAD + 1)); }; }
STATE=$T/state/ostrobar-rs/pills/clock
# each: its time, whether it's daily and on, and its label
kept() { python3 -c "import json; print(' '.join('%02d:%02d%s%s%s%s' % (*divmod(a['minutes'], 60), '*' if a['daily'] else '', '' if a['on'] else '-', 'z' if a['snoozed'] else '', a['label'] and '=' + a['label']) for a in json.load(open('$STATE/alarms.json'))))"; }
# alarms SECONDS DAILY LABEL…: those that ring so many seconds from now, as if the bar had been started again
alarms() { mkdir -p "$STATE"; python3 - "$@" >"$STATE/alarms.json" <<'P'
import json, sys, time
now, args = time.time(), sys.argv[1:]
one = lambda i, s, daily, label: {"id": str(i + 1), "minutes": (t := time.localtime(now + int(s))).tm_hour * 60 + t.tm_min, "daily": daily == "daily", "on": True, "at": int((now + int(s)) * 1000), "snoozed": None, "label": label}
print(json.dumps([one(i, *args[i * 3:i * 3 + 3]) for i in range(len(args) // 3)]))
P
}
ESC=1 TAB=15 SPACE=57 ENTER=28
extras='"extras": { "clock.alarm": true, "taker.note": true }'
setup() { config <<<"{ \"language\": \"en\", ${2:+$2,} \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"], \"center\": [{ \"clock\": { ${1} } }] }, $extras }"; }
standins; players; setup
begin; point 600 600; sleep 0.5; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5
X=$(o bar pills | python3 -c "import json, sys; print(next(round(p['x']) for p in json.load(sys.stdin) if p['pill'] == 'clock') + 20)")

echo "== made with the keyboard"
o bar navTo clock; sleep 0.4; key $SPACE; to "toggle button: Alarm"; key $SPACE; shot Virtual-1 none
to "toggle button: 07:30"; key $SPACE; to "text: Alarm"; ydotool key 29:1 30:1 30:0 29:0; wtype "0643"; to "toggle button: every day"; key $SPACE
to "button: Add the alarm"; key $SPACE; ok "a typed time, every day" "$(kept)" "06:43*"; ok "its unit" "$(units)" "ostrobar-rs-alarm-$(python3 -c "import json; print(json.load(open('$STATE/alarms.json'))[0]['id'])").timer waiting"; shot Virtual-1 one
to "switch: 06:43, every day*"; key $SPACE; sleep 0.6; ok "off: no unit" "$(kept) $(units)" "06:43*- "; shot Virtual-1 off; key $SPACE
to "toggle button: 06:43, every day"; key $SPACE; ok "once" "$(kept)" "06:43"; to "button: 06:43, Delete"; key $SPACE; ok "and gone" "$(kept)" ""; key $ESC $ESC; point 600 600

echo "== by commands"
ok "added" "$(o clock alarm add 23:59) $(o clock alarm add 7:30 pm) $(kept)" "Alarm 23:59 Alarm 19:30 19:30 23:59"; o clock alarm add 25:00 >/dev/null; ok "no time: not 0" "$?" 1
o clock alarm remove 19:30; ok "removed" "$(kept)" "23:59"; ok "none to stop" "$(o clock alarm stop)" "ostrobar-rs: nothing rings"
for t in 1:00 2:00 3:00 4:00 5:00; do o clock alarm add $t >/dev/null; done; o clock alarm; sleep 0.6; ok "its page" "$(open)" '"open":"full"'; shot Virtual-1 many; o clock timer; sleep 0.4; ok "the other page, still open" "$(open)" '"open":"full"'; o clock timer; sleep 0.5; ok "and closed" "$(open)" ""

echo "== ringing"
again() { end; nounits; alarms "$@"; begin; : >"$T/notes"; : >"$T/music"; : >"$HEARD"; sleep 3; }
again 4 once Dentist 400 daily ""; now=$(date +%H:%M); ok "it rings" "$(open) $(sounds)" '"open":"full" on'; shot Virtual-1 rings; ok "said" "$(said "$T/notes" | sed 's/[0-9:]\{5\}/T/')" "Alarm T Dentist"; ok "elsewhere too" "$(grep -c 'taker.note from clock: notification ⏰ Alarm .* · Dentist' "$HEARD")" 1
ok "on Stop" "$(on)" "button: Stop"; key $SPACE; sleep 0.5; ok "stopped: it stays, off" "$(open) $(sounds) $(kept | grep -o '[^ ]*Dentist' | cut -c6-) $(said "$T/music")" " 0 -=Dentist one Pause;one Play"
again 4 daily ""; to "button: snooze 5 min"; key $SPACE; sleep 0.8; ok "snoozed" "$(open) $(sounds) $(kept | cut -c6-) $(units)" ' 0 *z ostrobar-rs-alarm-1.timer waiting'; point 600 600; shot Virtual-1 snoozed
setup '"snooze": 9'; again 4 daily ""; to "button: snooze 9 min"; key $SPACE; sleep 0.8; ok "as long as you say" "$(on | grep -c 'snooze 9')" 1; setup
again 4 once ""; choose again; ok "snoozed in its notification" "$(open) $(sounds) $(kept | cut -c6-)" " 0 -z"
again 4 once ""; choose stop; ok "stopped there" "$(open) $(sounds) $(kept | cut -c6-)" " 0 -"
again 4 once ""; o clock alarm snooze; sleep 0.4; ok "by a command" "$(sounds) $(kept | cut -c6-)" "0 -z"
again 4 once one 5 daily two; sleep 1; ok "two at once" "$(said "$T/notes" | sed 's/[0-9:]\{5\}/T/g')" "Alarm T one;Alarm T two"; o clock alarm stop; sleep 0.4; ok "one answer for both" "$(sounds) $(kept | sed 's/[0-9:]\{5\}//g') $(said "$T/music")" "0 -=one *=two one Pause;one Play"
again 6 once ""; o clock alarm; sleep 0.6; ok "its page is open" "$(on)" "button: Add the alarm"; sleep 3.5; ok "it rings there: the keyboard's on Stop" "$(sounds) $(on)" "on button: Stop"; key $SPACE; ok "and stops" "$(sounds)" 0
again 8 once ""; o clock alarm; sleep 0.6; for i in 1 2; do ydotool key 42:1 $TAB:1 $TAB:0 42:0; sleep 0.3; done; ok "in the field" "$(on)" "text: Alarm"; ydotool key 29:1 30:1 30:0 29:0; wtype "0512"; sleep 4.5; ok "typing doesn't silence it" "$(sounds) $(open)" 'on "open":"full"'; o clock alarm stop
again 4 once ""; ok "it rings" "$(sounds)" on; o clock timer start 10 >/dev/null; sleep 0.4; ok "a timer set meanwhile silences it, and runs" "$(sounds) $(o clock timer state)" "0 running"; o clock timer reset >/dev/null

echo "== missed"
end; nounits; alarms -3600 once Lunch -7200 daily "" 4000 once ""; : >"$T/notes"; begin; ok "told of, once" "$(said "$T/notes" | sed 's/[0-9:]\{5\}/T/g') $(sounds)" "Missed alarm T · Lunch, T (the computer was off) 0"; ok "the daily one goes on" "$(kept | sed 's/[0-9:]\{5\}//g' | tr ' ' '\n' | sort | paste -sd' ')" " * -=Lunch"
end; begin; ok "not again" "$(said "$T/notes")" ""

echo "== for other pills"
end; nounits; rm "$STATE/alarms.json"; begin
event() { printf 'BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:%s\r\nDTSTART:%s\r\nSUMMARY:%s\r\nBEGIN:VALARM\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR' "$1" "$2" "$3"; }
day=$(date -d '+3 days' +%Y%m%d)
ok "who takes an event" "$(o giver targets text/calendar)" clock.alarm
r=$(o giver send clock.alarm text/calendar "$(event a ${day}T101000 Dentist)"); ok "an alarm at its reminder" "${r#* } $(kept)" "Alarm 10:00 10:00=Dentist"
r=$(o giver send clock.alarm text/calendar "$(event a ${day}T111500 Dentist)"); ok "moved, not doubled" "${r#* } $(kept)" "Alarm 11:05 11:05=Dentist"
ok "active" "$(o giver state clock.alarm "${r%% *}")" active; : >"$T/focus"; o clock alarm; sleep 0.8; ok "opened the first time, on its page: the keyboard's on +" "$(on)" "button: Add the alarm"; shot Virtual-1 event; o clock alarm; sleep 0.4
ok "a day that's been" "$(o giver send clock.alarm text/calendar "$(event a 20200101T101000 Old)")" "None Old: that time has passed"; ok "and said" "$(said "$T/notes")" "No alarm set Old: that time has passed"
ok "a whole day" "$(o giver send clock.alarm text/calendar "$(event a $day Party)")" "None Party: a whole day has no time to ring at"; ok "a reminder ages before" "$(o giver send clock.alarm text/calendar "$(event a ${day}T101000 Far | sed "s/PT10M/PT999999999999999S/")")" "None Far: that time has passed"; ok "nonsense" "$(o giver send clock.alarm text/calendar hello)" "None This isn't an event"
o giver withdraw clock.alarm "${r%% *}" >/dev/null; sleep 0.4; ok "taken back" "$(kept)" ""; ok "and gone" "$(o giver state clock.alarm "${r%% *}")" gone

echo "== its own clock"
setup '"dateTime": { "clock": "12h", "date": "ddd d MMM" }, "ringElsewhere": false'; sleep 1.6; o clock alarm add 19:30 >/dev/null; o clock alarm; sleep 0.6; shot Virtual-1 twelve; o clock alarm; ok "said so" "$(o clock alarm add 19:30)" "Alarm 7:30 PM"
again 4 once ""; ok "not elsewhere, when that's off" "$(sounds) $(grep -c notification "$HEARD")" "on 0"; o clock alarm stop

echo "== without the bar"
export PATH=$WAS; end; nounits; alarms 8 once Dentist; begin; sleep 1; ok "its unit" "$(units)" "ostrobar-rs-alarm-1.timer waiting"; end; n=0; until pgrep -f "pw-play /usr" >/dev/null || [ $((n += 1)) -gt 55 ]; do sleep 0.2; done; ok "it rings" "$(units) $(pgrep -f 'pw-play /usr' | wc -l | sed 's/[1-9]/on/')" "ostrobar-rs-alarm-1.service running on"
standins; : >"$T/notes"; begin; ok "the bar's back: not missed, and off" "$(said "$T/notes") $(kept | cut -c6-) $(sounds)" " -=Dentist 0"; nounits; sleep 0.5; ok "nothing left" "$(units) $(pgrep -f 'pw-play /usr' | wc -l)" " 0"
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0
grep -E "WARN|warn|CRITICAL|panick|error|clock" "$LOG" | cut -c1-160 | sort | uniq -c | head -8
echo "$BAD failed"
