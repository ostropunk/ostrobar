# bash tests/vm/calendar.sh: the calendar pill: the month, a day, a week, an event, its keys. khal is the real one, with made-up calendars.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/bin" "$T/config/khal" "$T/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{taker,giver} "$T/config/ostrobar/pills/"
# Each run of khal is written down. $T/mode is ok, broken or slow. A slow one answers late, with what it read at the start
printf '#!/bin/sh\necho "$*" >>"%s/khal"\ncase "$(cat "%s/mode")" in ok) exec /usr/bin/khal "$@" ;; slow) says=$(/usr/bin/khal "$@"); sleep 4; echo "$says" ;; *) exit 1 ;; esac\n' "$T" "$T" >"$T/bin/khal"; chmod +x "$T/bin/khal"; echo ok >"$T/mode"; : >"$T/khal"
# A stand-in for vdirsyncer. Each sync is written down. Its config names the pair that has the calendars
printf '#!/bin/sh\necho "$*" >>"%s/synced"\n' "$T" >"$T/bin/vdirsyncer"; chmod +x "$T/bin/vdirsyncer"; : >"$T/synced"
printf '[pair calendar]\na = "google"\nb = "local"\n[storage local]\ntype = "filesystem"\npath = "%s/calendars/"\n' "$T" >"$T/vdirsyncer"
# A stand-in for curl, for the place search. Each request is written to $T/asked
cat >"$T/bin/curl" <<C
#!/bin/sh
grep -E '^url' >>"$T/asked"; printf '{"features": [{"geometry": {"coordinates": [18.07, 59.33]}, "properties": {"name": "X"}}]}\n200'
C
chmod +x "$T/bin/curl"; : >"$T/asked"
# Gives a trip to the concert: by bus, half an hour before
START=$(date -d '4 days 19:00' +%s000); LEAVE_BY="[{\"mode\": \"transit\", \"leave\": $((START - 1800000)), \"arrive\": $((START - 300000)), \"label\": \"bus 4\"}]"; export LEAVE_BY
export PATH=$T/bin:$PATH HEARD=$T/heard VDIRSYNCER_CONFIG=$T/vdirsyncer
cat >"$T/config/khal/config" <<K
[calendars]
[[all]]
path = $T/calendars/*
type = discover
[sqlite]
path = $T/khal.db
[locale]
timeformat = %H:%M
dateformat = %Y-%m-%d
longdateformat = %Y-%m-%d
datetimeformat = %Y-%m-%d %H:%M
longdatetimeformat = %Y-%m-%d %H:%M
K
# event CALENDAR UID START END [LINE…]: adds an event. Times are days from today, with or without a time of day
event() { python3 - "$T/calendars" "$@" <<'P'
import datetime as dt, pathlib, sys
root, calendar, uid, start, end, *more = sys.argv[1:]
def at(name, said):
    days, _, time = said.partition("T")
    day = (dt.date.today() + dt.timedelta(days=int(days))).strftime("%Y%m%d")
    return f"{name}:{day}T{time}00" if time else f"{name};VALUE=DATE:{day}"
lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//test//EN", "BEGIN:VEVENT", f"UID:{uid}", "DTSTAMP:20260101T000000Z", at("DTSTART", start), at("DTEND", end), *more, "END:VEVENT", "END:VCALENDAR", ""]
(pathlib.Path(root) / calendar / f"{uid}.ics").write_text("\r\n".join(lines))
P
}
calendar() { mkdir -p "$T/calendars/$1"; echo "$2" >"$T/calendars/$1/displayname"; echo "$3" >"$T/calendars/$1/color"; }
calendar home Home "#4986E7FF"; calendar work Work "#F83A22FF"; calendar x@virtual Holidays "#16A765FF"
event home soon 2T1800 2T1900 SUMMARY:Choir; event home dentist 0T1400 0T1445 SUMMARY:Dentist "LOCATION:Main street 1\\, Town" "DESCRIPTION:Bring the card."
event home concert 4T1900 4T2100 SUMMARY:Concert "LOCATION:Main street 1"; event home yearly 5T1200 5T1300 SUMMARY:Shared RRULE:FREQ=YEARLY; event work meeting 0T0900 0T1000 SUMMARY:Meeting; event home trip 0 3 SUMMARY:Trip; event x@virtual day 1 2 "SUMMARY:Test Day" "DESCRIPTION:Public holiday"
# What a screen reader says after the name of what the keyboard is on
about() { python3 "$REPO/tests/vm/about.py"; }
reads() { wc -l <"$T/khal"; }
day() { LC_ALL=C date -d "$1" "+${2:-%A %-d %B %Y}"; }
WEATHER="{\"days\": [{\"date\": \"$(date +%F)\", \"condition\": \"snow\", \"min\": -3.6, \"max\": 1.2}]}"; export WEATHER
config <<<"{ \"language\": \"en\", \"location\": { \"name\": \"Teststad\", \"lat\": 59.3, \"lon\": 18.1 }, \"bar\": { \"left\": [\"clock\", { \"calendar\": { \"folder\": \"$T/calendars\" } }], \"right\": [\"taker\", \"giver\"] }, \"extras\": { \"taker.good\": true, \"taker.show\": true, \"calendar.add\": true }}"; begin; listen

echo "== the tab, and the month under it"
ok "read once" "$(reads)" 1
o bar navTo calendar >/dev/null; sleep 0.6; ok "the date" "$(on)" "button: Calendar: $(day today)"; shot Virtual-1 calendar-tab
o calendar peek >/dev/null; sleep 1; shot Virtual-1 calendar-peek; ok "nothing new to read" "$(reads)" 1
key $ESC $ESC

echo "== the whole calendar"
o calendar open >/dev/null; sleep 1; echo "     $(on)"
ok "the keyboard is on today, which says what's on" "$(on)" "button: $(day today), today"; ok "and what's on, after that" "$(about)" "all day Trip, 09:00 Meeting, 14:00 Dentist"; shot Virtual-1 calendar-day
key $RIGHT; ok "→ the day after" "$(on) $(about)" "button: $(day tomorrow) all day Trip, Test Day"
sleep 0.4; shot Virtual-1 calendar-other; key $LEFT
key $DOWN; ok "↓ the week after" "$(on | grep -c "$(day '7 days')")" 1; key $UP $UP; ok "↑ and the one before" "$(on | grep -c "$(day '7 days ago')")" 1; key $DOWN
key 102; ok "Home: the week's first day" "$(on | grep -c ' Monday\| Monday ')" 1; key 107; ok "End: its last" "$(on | grep -c ' Sunday ')" 1; key 20
key 109; sleep 1; ok "PageDown: the same day a month later" "$(on | grep -c "$(python3 -c 'import datetime as d, calendar as c
t = d.date.today(); y, m = t.year + t.month // 12, t.month % 12 + 1; n = t.replace(year=y, month=m, day=min(t.day, c.monthrange(y, m)[1])); print(f"{n:%A} {n.day} {n:%B} {n.year}")')")" 1; key 104; sleep 1; key 20; sleep 0.5
key $ENTER; ok "Enter: on to the day's events" "$(on | grep -c 'all day, Trip')" 1
echo "     $(reach 'Dentist, Main')"; ok "the day's events" "$(on | grep -c '14:00–14:45, Dentist, Main street 1, Town')" 1
key $ENTER; sleep 0.5; shot Virtual-1 calendar-event; ok "one in full, with a way back" "$(on)" "button: Back"
key $SPACE; sleep 0.5; ok "back to its row" "$(on | grep -c 'Dentist, Main')" 1
key $ENTER; sleep 0.5; key $ESC; sleep 0.5; ok "Esc: back to its row too" "$(on | grep -c 'Dentist, Main')" 1; ok "and it's still open" "$(open)" '"open":"full"'

echo "== its keys"
key 17; sleep 0.4; shot Virtual-1 calendar-week; echo "     $(on)"; ok "w: the week" "$(on | grep -cE '^button: Week [0-9]+$')" 1
before=$(reads); key 49; sleep 1.2; shot Virtual-1 calendar-next; echo "     $(on)"
key 32; key 49; sleep 1.2; ok "n: another month is read" "$([ "$(reads)" -gt "$before" ] && echo yes)" yes; shot Virtual-1 calendar-month
# A button with a shortcut shows it when the pointer rests on the button. "+" has "c"
point 862 50; point 863 51; sleep 1.5; shot Virtual-1 calendar-tip
key 20; sleep 1; ok "t: today" "$(on | grep -c "$(day today)")" 1
key 42+12; sleep 0.5; shot Virtual-1 calendar-keys; echo "     $(on)"
key $ESC; sleep 0.5; ok "Esc: the keys go, the card stays" "$(on | grep -c "$(day today)")$(open)" '1"open":"full"'

echo "== adding, changing, deleting"
key 46; sleep 0.5; shot Virtual-1 calendar-new; ok "c: a new event, the keyboard in its title" "$(on | grep -c 'Title')" 1
key $ESC; sleep 0.5; ok "Esc: the form goes, the card stays" "$(on | grep -c "$(day today)")$(open)" '1"open":"full"'
key 46; sleep 0.5; announced >/dev/null; wtype -k Return; sleep 0.6; ok "no title: it's said" "$(announced)" "The event needs a title"; shot Virtual-1 calendar-no-title; wtype -k Return; sleep 0.6; ok "again: said again" "$(announced)" "The event needs a title"
wtype 'Lunch'; sleep 0.6; shot Virtual-1 calendar-title; reach Location $TAB >/dev/null; wtype 'Café 9'; wtype -k Return; sleep 1.5; ok "it says that it's saved" "$(announced | grep -o 'Saved' | wc -l)" 1; shot Virtual-1 calendar-saved
new=$(grep -l 'SUMMARY:Lunch' "$T"/calendars/*/*.ics); ok "written into the first calendar" "$(dirname "$new")" "$T/calendars/home"; cat "$new"
ok "with the place" "$(grep -c 'LOCATION:Café 9' "$new")" 1; ok "and synced" "$(cat "$T/synced")" "sync calendar/home"
sleep 1; ok "it's read again, the keyboard on the day" "$(about | grep -c 'Lunch')" 1
key $ENTER; echo "     $(reach 'Lunch')"; key 18; sleep 0.5; shot Virtual-1 calendar-edit; ok "e: the form, filled in" "$(on | grep -c 'Title')" 1
key 29+30; wtype 'Lunch with Ann'; wtype -k Return; sleep 1.5
ok "changed in place" "$(grep -c 'SUMMARY:Lunch with Ann' "$new")$(grep -c 'SEQUENCE:1' "$new")$(grep -c 'LOCATION:Café 9' "$new")" 111
ok "synced before and after" "$(tail -2 "$T/synced" | paste -sd,)" "sync calendar/home,sync calendar/home"
key $ENTER; echo "     $(reach 'Lunch with Ann')"; key 111; sleep 0.5; shot Virtual-1 calendar-delete; ok "Delete: asked first" "$(on)" "button: Delete this event? Cancel"
key $ESC; sleep 0.5; ok "Esc: not deleted, back on the event" "$(on)$([ -f "$new" ] && echo kept)" "button: Backkept"
key 111; sleep 0.5; key $TAB; key $SPACE; sleep 1.5; ok "deleted, and said so" "$([ -f "$new" ] || echo gone)$(on | grep -c "$(day today)")" gone1
key $RIGHT $RIGHT $RIGHT $RIGHT $RIGHT $ENTER; echo "     $(reach 'Shared')"; key 18; sleep 0.5; shot Virtual-1 calendar-repeats
ok "e on one that repeats: why not, and no form" "$(on)$(grep -c 'SUMMARY:Shared' "$T/calendars/home/yearly.ics")" "button: Back1"

echo "== on a side bar"
key $ESC $ESC; cp "$CONFIG" "$T/across"; python3 - "$CONFIG" <<'P'
import json, sys
c = json.load(open(sys.argv[1])); c["bar"] = {"side": {"left": {"top": [c["bar"]["left"][1]]}}}; json.dump(c, open(sys.argv[1], "w"))
P
sleep 2.5; read -r x y < <("$BIN" bar pills | python3 -c 'import json, sys
p = json.load(sys.stdin)[0]; print(round(p["x"] + p["width"] / 2), round(p["y"] + p["height"] / 2))')
point "$x" "$y"; sleep 0.8; shot Virtual-1 calendar-fold; point 600 600; sleep 1; cp "$T/across" "$CONFIG"; sleep 2.5

echo "== when khal can't"
key $ESC $ESC; echo broken >"$T/mode"; event home new 0T2000 0T2100 SUMMARY:New
python3 - "$CONFIG" <<'P'
import json, sys
c = json.load(open(sys.argv[1])); c["bar"]["left"][1]["calendar"]["rows"] = 12; json.dump(c, open(sys.argv[1], "w"))
P
sleep 1.5; o calendar open >/dev/null; sleep 1; shot Virtual-1 calendar-broken; ok "said on the bar's side too" "$(grep -c panicked "$LOG")" 0
key $ESC $ESC; echo ok >"$T/mode"; o calendar open >/dev/null; sleep 1.2; ok "opened again it's read again" "$(about | grep -c '20:00 New')" 1
key $ESC $ESC
echo "== from other pills"
# ics UID TITLE: an event today at 15:00–16:00, with a reminder 10 minutes before
ics() { python3 -c 'import datetime as d, sys; t = d.datetime.now().astimezone().replace(hour=15, minute=0, second=0, microsecond=0); z = lambda x: x.astimezone(d.timezone.utc).strftime("%Y%m%dT%H%M%SZ"); print("\r\n".join(["BEGIN:VCALENDAR", "VERSION:2.0", "BEGIN:VEVENT", "UID:" + sys.argv[1], "SUMMARY:" + sys.argv[2], "DTSTART:" + z(t), "DTEND:" + z(t + d.timedelta(hours=1)), "BEGIN:VALARM", "TRIGGER:-PT10M", "END:VALARM", "END:VEVENT", "END:VCALENDAR"]))' "$@"; }
r=$(o giver send calendar.add text/calendar "$(ics sent1 Ferry)"); ok "taken" "${r#* }" "In the calendar"; sleep 1.5
ok "into the first calendar, under its own UID, with its reminder" "$(grep -c 'SUMMARY:Ferry\|TRIGGER:-PT10M' "$T/calendars/home/sent1.ics")" 2
r2=$(o giver send calendar.add text/calendar "$(ics sent2 'Later ferry')"); sleep 1.5
ok "sent again: the same id, and it replaces the first" "${r2%% *} $(ls "$T/calendars/home" | grep -c sent1) $(ls "$T/calendars/home" | grep -c sent2)" "${r%% *} 0 1"
ok "what became of it" "$(o giver state calendar.add "${r%% *}")" "$([ "$(date +%H)" -lt 16 ] && echo active || echo done)"
from=$(date -d 'today 00:00' +%s000); to=$(date -d 'tomorrow 00:00' +%s000)
a=$(o giver ask events "{\"from\": $from, \"to\": $to}"); echo "     $a" | cut -c1-200
ok "the events question: today's" "$(echo "$a" | grep -o '"title": "[^"]*"' | paste -sd,)" '"title": "Trip","title": "Meeting","title": "Dentist","title": "Later ferry","title": "New"'
ok "too long a question isn't answered" "$(o giver ask events "{\"from\": $from, \"to\": $((to + 40 * 86400000))}")" nothing
o giver withdraw calendar.add "${r%% *}" >/dev/null; sleep 1.5; ok "taken back: deleted" "$(ls "$T/calendars/home" | grep -c sent2)" 0
echo slow >"$T/mode"; before=$(reads); sed -i 's/"rows": 12/"rows": 13/' "$CONFIG"; for _ in $(seq 20); do [ "$(reads)" -gt "$before" ] && break; sleep 0.1; done; sleep 1; echo ok >"$T/mode"
r=$(o giver send calendar.add text/calendar "$(ics sent3 Tram)"); ok "added while the calendars are being read" "$([ "$(reads)" -gt "$before" ] && echo reading) ${r#* }" "reading In the calendar"
sleep 5; o calendar open >/dev/null; sleep 1; ok "it's shown, though that reading began before it" "$(about | grep -c 'Tram')" 1; key $ESC $ESC; o giver withdraw calendar.add "${r%% *}" >/dev/null; sleep 1.5

echo "== an event's place, when to leave, where it goes"
o calendar open >/dev/null; sleep 0.8; : >"$HEARD"
key $RIGHT $RIGHT $RIGHT $RIGHT $ENTER; echo "     $(reach 'Concert')"; key $ENTER; sleep 2; shot Virtual-1 calendar-around
ok "its place searched, near the bar's" "$(grep -c 'photon.komoot.io/api/?q=Main%20street%201&limit=1&lat=59.3&lon=18.1&lang=en' "$T/asked")" 1
ok "when to leave, asked from home" "$(grep -c '^asked leave-by .*"arrive": '"$START"'.*"modes": \["transit"\]' "$HEARD")" 1
echo "     $(reach 'The good' $TAB)"; key $SPACE; sleep 0.8
ok "a reminder when it's time to go" "$(grep -c 'taker.good from calendar: text/calendar .*UID:concert-leave.*TRIGGER:-PT30M' <<<"$(tr -d '\r\n' <"$HEARD")")" 1
echo "     $(reach 'The show' $TAB)"; key $SPACE; sleep 0.8; shot Virtual-1 calendar-sent
ok "the place" "$(grep -c 'taker.show from calendar: geo geo:59.33,18.07?q=Main%20street%201' "$HEARD")" 1
printf '#!/bin/sh\necho "$*" >>"%s/notified"\n' "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; touch "$HEARD.refuse"; key $SPACE; sleep 0.8; ok "refused: that's told" "$(grep -c "The show: it wasn't sent. Try again." "$T/notified")" 1; rm "$HEARD.refuse"
o calendar open >/dev/null; sleep 0.3; ok "searched once" "$(grep -c 'q=Main%20street%201&' "$T/asked")" 1
key $ESC $ESC
# In another language, the text for sending things to the pill has the pill's name in that language
config <<<"$(sed 's/"language": "en"/"language": "sv"/' "$CONFIG")"; sleep 1.6; ok "its name for the others, in the new language" "$(o giver labels text/calendar | grep -o Kalender)" Kalender

echo "== its set-up, with the real khal"
mkdir "$T/new"; printf 'Make\ty\nEnter to stop here\t3\nA name\tMy days\n' >"$T/answers"
set_up() { env -u VDIRSYNCER_CONFIG HOME="$T/new" XDG_CONFIG_HOME="$T/new/.config" XDG_DATA_HOME="$T/new/.local/share" XDG_STATE_HOME="$T/new/.state" LANG=C.UTF-8 timeout 60 python3 "$REPO/tests/vm/answers.py" "$T/answers" "$REPO/target/release/ostrobar-setup" --pill calendar | tr -d '\r' >"$T/set-up"; }
set_up; ok "khal reads what it made" "$(grep '^khal sees' "$T/set-up")" "khal sees 1 calendar: My days. The pill shows it."
grep -q 'khal sees' "$T/set-up" || tail -8 "$T/set-up"
grep -iE "refused|warn|error" "$LOG" | grep -v khal | head; echo "$BAD failed"
