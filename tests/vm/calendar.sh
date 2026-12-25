# bash tests/vm/calendar.sh: the calendar pill: the month, a day, a week, an event, its keys. khal is the real one, with made-up calendars.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/bin" "$TEST_DIR/config/khal" "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{taker,giver} "$TEST_DIR/config/ostrobar/pills/"
# Each run of khal is written down. $TEST_DIR/mode is ok, broken or slow. A slow one answers late, with what it read at the start
printf '#!/bin/sh\necho "$*" >>"%s/khal"\ncase "$(cat "%s/mode")" in ok) exec /usr/bin/khal "$@" ;; slow) answer=$(/usr/bin/khal "$@"); sleep 4; echo "$answer" ;; *) exit 1 ;; esac\n' "$TEST_DIR" "$TEST_DIR" >"$TEST_DIR/bin/khal"; chmod +x "$TEST_DIR/bin/khal"; echo ok >"$TEST_DIR/mode"; : >"$TEST_DIR/khal"
# A stand-in for vdirsyncer. Each sync is written down. Its config names the pair that has the calendars
printf '#!/bin/sh\necho "$*" >>"%s/synced"\n' "$TEST_DIR" >"$TEST_DIR/bin/vdirsyncer"; chmod +x "$TEST_DIR/bin/vdirsyncer"; : >"$TEST_DIR/synced"
printf '[pair calendar]\na = "google"\nb = "local"\n[storage local]\ntype = "filesystem"\npath = "%s/calendars/"\n' "$TEST_DIR" >"$TEST_DIR/vdirsyncer"
# A stand-in for curl, for the place search. Each request is written to $TEST_DIR/asked
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
grep -E '^url' >>"$TEST_DIR/asked"; printf '{"features": [{"geometry": {"coordinates": [18.07, 59.33]}, "properties": {"name": "X"}}]}\n200'
C
chmod +x "$TEST_DIR/bin/curl"; : >"$TEST_DIR/asked"
# Gives a trip to the concert: by bus, half an hour before
CONCERT_START=$(date -d '4 days 19:00' +%s000); LEAVE_BY="[{\"mode\": \"transit\", \"leave\": $((CONCERT_START - 1800000)), \"arrive\": $((CONCERT_START - 300000)), \"label\": \"bus 4\"}]"; export LEAVE_BY
export PATH=$TEST_DIR/bin:$PATH MESSAGE_LOG=$TEST_DIR/heard VDIRSYNCER_CONFIG=$TEST_DIR/vdirsyncer
cat >"$TEST_DIR/config/khal/config" <<K
[calendars]
[[all]]
path = $TEST_DIR/calendars/*
type = discover
[sqlite]
path = $TEST_DIR/khal.db
[locale]
timeformat = %H:%M
dateformat = %Y-%m-%d
longdateformat = %Y-%m-%d
datetimeformat = %Y-%m-%d %H:%M
longdatetimeformat = %Y-%m-%d %H:%M
K
# add_event CALENDAR UID START END [LINE…]: adds an event. Times are days from today, with or without a time of day
add_event() { python3 - "$TEST_DIR/calendars" "$@" <<'P'
import datetime as dt, pathlib, sys
root, calendar, uid, start, end, *extra_lines = sys.argv[1:]
def date_line(name, when):
    days, _, time = when.partition("T")
    day = (dt.date.today() + dt.timedelta(days=int(days))).strftime("%Y%m%d")
    return f"{name}:{day}T{time}00" if time else f"{name};VALUE=DATE:{day}"
lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//test//EN", "BEGIN:VEVENT", f"UID:{uid}", "DTSTAMP:20260101T000000Z", date_line("DTSTART", start), date_line("DTEND", end), *extra_lines, "END:VEVENT", "END:VCALENDAR", ""]
(pathlib.Path(root) / calendar / f"{uid}.ics").write_text("\r\n".join(lines))
P
}
add_calendar() { mkdir -p "$TEST_DIR/calendars/$1"; echo "$2" >"$TEST_DIR/calendars/$1/displayname"; echo "$3" >"$TEST_DIR/calendars/$1/color"; }
add_calendar home Home "#4986E7FF"; add_calendar work Work "#F83A22FF"; add_calendar x@virtual Holidays "#16A765FF"
add_event home soon 2T1800 2T1900 SUMMARY:Choir; add_event home dentist 0T1400 0T1445 SUMMARY:Dentist "LOCATION:Main street 1\\, Town" "DESCRIPTION:Bring the card."
add_event home concert 4T1900 4T2100 SUMMARY:Concert "LOCATION:Main street 1"; add_event home yearly 5T1200 5T1300 SUMMARY:Shared RRULE:FREQ=YEARLY; add_event work meeting 0T0900 0T1000 SUMMARY:Meeting; add_event home trip 0 3 SUMMARY:Trip; add_event x@virtual day 1 2 "SUMMARY:Test Day" "DESCRIPTION:Public holiday"
# What a screen reader says after the name of what the keyboard is on
khal_run_count() { wc -l <"$TEST_DIR/khal"; }
english_date() { LC_ALL=C date -d "$1" "+${2:-%A %-d %B %Y}"; }
WEATHER="{\"days\": [{\"date\": \"$(date +%F)\", \"condition\": \"snow\", \"min\": -3.6, \"max\": 1.2}]}"; export WEATHER
write_config <<<"{ \"language\": \"en\", \"location\": { \"name\": \"Teststad\", \"lat\": 59.3, \"lon\": 18.1 }, \"bar\": { \"left\": [\"clock\", { \"calendar\": { \"folder\": \"$TEST_DIR/calendars\" } }], \"right\": [\"taker\", \"giver\"] }, \"extras\": { \"taker.good\": true, \"taker.show\": true, \"calendar.add\": true }}"; start_bar; record_focus

echo "== the tab, and the month under it"
expect "khal is run only once" "$(khal_run_count)" 1
ostrobar bar navTo calendar >/dev/null; sleep 0.6; expect "the tab says today's date" "$(focused)" "button: Calendar: $(english_date today)"; screenshot Virtual-1 calendar-tab
ostrobar calendar peek >/dev/null; sleep 1; screenshot Virtual-1 calendar-peek; expect "nothing new to read" "$(khal_run_count)" 1
press_key $ESC $ESC

echo "== the whole calendar"
ostrobar calendar open >/dev/null; sleep 1; echo "     $(focused)"
expect "the keyboard is on today, which says what's on" "$(focused)" "button: $(english_date today), today"; expect "and what's on, after that" "$(focused_details)" "all day Trip, 09:00 Meeting, 14:00 Dentist"; screenshot Virtual-1 calendar-day
press_key $RIGHT; expect "→ the day after" "$(focused) $(focused_details)" "button: $(english_date tomorrow) all day Trip, Test Day"
sleep 0.4; screenshot Virtual-1 calendar-other; press_key $LEFT
press_key $DOWN; expect "↓ the week after" "$(focused | grep -c "$(english_date '7 days')")" 1; press_key $UP $UP; expect "↑ and the one before" "$(focused | grep -c "$(english_date '7 days ago')")" 1; press_key $DOWN
press_key 102; expect "Home: the week's first day" "$(focused | grep -c ' Monday\| Monday ')" 1; press_key 107; expect "End: its last" "$(focused | grep -c ' Sunday ')" 1; press_key 20
press_key 109; sleep 1; expect "PageDown: the same day a month later" "$(focused | grep -c "$(python3 -c 'import datetime as dt, calendar as cal
today = dt.date.today(); year, month = today.year + today.month // 12, today.month % 12 + 1; next_month = today.replace(year=year, month=month, day=min(today.day, cal.monthrange(year, month)[1])); print(f"{next_month:%A} {next_month.day} {next_month:%B} {next_month.year}")')")" 1; press_key 104; sleep 1; press_key 20; sleep 0.5
press_key $ENTER; expect "Enter: on to the day's events" "$(focused | grep -c 'all day, Trip')" 1
echo "     $(move_focus_to 'Dentist, Main')"; expect "the day's events" "$(focused | grep -c '14:00–14:45, Dentist, Main street 1, Town')" 1
press_key $ENTER; sleep 0.5; screenshot Virtual-1 calendar-event; expect "one in full, with a way back" "$(focused)" "button: Back"
press_key $SPACE; sleep 0.5; expect "back to its row" "$(focused | grep -c 'Dentist, Main')" 1
press_key $ENTER; sleep 0.5; press_key $ESC; sleep 0.5; expect "Esc: back to its row too" "$(focused | grep -c 'Dentist, Main')" 1; expect "and it's still open" "$(card_state)" '"open":"full"'

echo "== its keys"
press_key 17; sleep 0.4; screenshot Virtual-1 calendar-week; echo "     $(focused)"; expect "w: the week" "$(focused | grep -cE '^button: Week [0-9]+$')" 1
runs_before=$(khal_run_count); press_key 49; sleep 1.2; screenshot Virtual-1 calendar-next; echo "     $(focused)"
press_key 32; press_key 49; sleep 1.2; expect "n: another month is read" "$([ "$(khal_run_count)" -gt "$runs_before" ] && echo yes)" yes; screenshot Virtual-1 calendar-month
# A button with a shortcut shows it when the pointer rests on the button. "+" has "c"
move_cursor 862 50; move_cursor 863 51; sleep 1.5; screenshot Virtual-1 calendar-tip
press_key 20; sleep 1; expect "t goes back to today" "$(focused | grep -c "$(english_date today)")" 1
press_key 42+12; sleep 0.5; screenshot Virtual-1 calendar-keys; echo "     $(focused)"
press_key $ESC; sleep 0.5; expect "Esc: the keys go, the card stays" "$(focused | grep -c "$(english_date today)")$(card_state)" '1"open":"full"'

echo "== adding, changing, deleting"
press_key 46; sleep 0.5; screenshot Virtual-1 calendar-new; expect "c: a new event, the keyboard in its title" "$(focused | grep -c 'Title')" 1
press_key $ESC; sleep 0.5; expect "Esc: the form goes, the card stays" "$(focused | grep -c "$(english_date today)")$(card_state)" '1"open":"full"'
press_key 46; sleep 0.5; take_announcements >/dev/null; wtype -k Return; sleep 0.6; expect "no title: it's said" "$(take_announcements)" "The event needs a title"; screenshot Virtual-1 calendar-no-title; wtype -k Return; sleep 0.6; expect "again: said again" "$(take_announcements)" "The event needs a title"
wtype 'Lunch'; sleep 0.6; screenshot Virtual-1 calendar-title; move_focus_to Location $TAB >/dev/null; wtype 'Café 9'; wtype -k Return; sleep 1.5; expect "it says that it's saved" "$(take_announcements | grep -o 'Saved' | wc -l)" 1; screenshot Virtual-1 calendar-saved
new_event=$(grep -l 'SUMMARY:Lunch' "$TEST_DIR"/calendars/*/*.ics); expect "written into the first calendar" "$(dirname "$new_event")" "$TEST_DIR/calendars/home"; cat "$new_event"
expect "with the place" "$(grep -c 'LOCATION:Café 9' "$new_event")" 1; expect "a new event runs the sync command for its calendar" "$(cat "$TEST_DIR/synced")" "sync calendar/home"
sleep 1; expect "it's read again, the keyboard on the day" "$(focused_details | grep -c 'Lunch')" 1
press_key $ENTER; echo "     $(move_focus_to 'Lunch')"; press_key 18; sleep 0.5; screenshot Virtual-1 calendar-edit; expect "e: the form, filled in" "$(focused | grep -c 'Title')" 1
press_key 29+30; wtype 'Lunch with Ann'; wtype -k Return; sleep 1.5
expect "changed in place" "$(grep -c 'SUMMARY:Lunch with Ann' "$new_event")$(grep -c 'SEQUENCE:1' "$new_event")$(grep -c 'LOCATION:Café 9' "$new_event")" 111
expect "synced before and after" "$(tail -2 "$TEST_DIR/synced" | paste -sd,)" "sync calendar/home,sync calendar/home"
press_key $ENTER; echo "     $(move_focus_to 'Lunch with Ann')"; press_key 111; sleep 0.5; screenshot Virtual-1 calendar-delete; expect "Delete: asked first" "$(focused)" "button: Delete this event? Cancel"
press_key $ESC; sleep 0.5; expect "Esc: not deleted, back on the event" "$(focused)$([ -f "$new_event" ] && echo kept)" "button: Backkept"
press_key 111; sleep 0.5; press_key $TAB; press_key $SPACE; sleep 1.5; expect "deleted, and said so" "$([ -f "$new_event" ] || echo gone)$(focused | grep -c "$(english_date today)")" gone1
press_key $RIGHT $RIGHT $RIGHT $RIGHT $RIGHT $ENTER; echo "     $(move_focus_to 'Shared')"; press_key 18; sleep 0.5; screenshot Virtual-1 calendar-repeats
expect "e on one that repeats: why not, and no form" "$(focused)$(grep -c 'SUMMARY:Shared' "$TEST_DIR/calendars/home/yearly.ics")" "button: Back1"

echo "== on a side bar"
press_key $ESC $ESC; cp "$CONFIG" "$TEST_DIR/across"; python3 - "$CONFIG" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); config["bar"] = {"side": {"left": {"top": [config["bar"]["left"][1]]}}}; json.dump(config, open(sys.argv[1], "w"))
P
sleep 2.5; read -r x y < <("$BIN" bar pills | python3 -c 'import json, sys
tab = json.load(sys.stdin)[0]; print(round(tab["x"] + tab["width"] / 2), round(tab["y"] + tab["height"] / 2))')
move_cursor "$x" "$y"; sleep 0.8; screenshot Virtual-1 calendar-fold; move_cursor 600 600; sleep 1; cp "$TEST_DIR/across" "$CONFIG"; sleep 2.5

echo "== when khal can't"
press_key $ESC $ESC; echo broken >"$TEST_DIR/mode"; add_event home new 0T2000 0T2100 SUMMARY:New
python3 - "$CONFIG" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); config["bar"]["left"][1]["calendar"]["rows"] = 12; json.dump(config, open(sys.argv[1], "w"))
P
sleep 1.5; ostrobar calendar open >/dev/null; sleep 1; screenshot Virtual-1 calendar-broken; expect "the card says that the calendars can't be read" "$(is_on_screen "^Your calendars can't be read")" yes; expect "the bar's log has no crash" "$(grep -c panicked "$BAR_LOG")" 0
press_key $ESC $ESC; echo ok >"$TEST_DIR/mode"; ostrobar calendar open >/dev/null; sleep 1.2; expect "opened again it's read again" "$(focused_details | grep -c '20:00 New')" 1
press_key $ESC $ESC
echo "== from other pills"
# event_ics UID TITLE: an event today at 15:00–16:00, with a reminder 10 minutes before
event_ics() { python3 -c 'import datetime as dt, sys; start = dt.datetime.now().astimezone().replace(hour=15, minute=0, second=0, microsecond=0); utc_text = lambda time: time.astimezone(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ"); print("\r\n".join(["BEGIN:VCALENDAR", "VERSION:2.0", "BEGIN:VEVENT", "UID:" + sys.argv[1], "SUMMARY:" + sys.argv[2], "DTSTART:" + utc_text(start), "DTEND:" + utc_text(start + dt.timedelta(hours=1)), "BEGIN:VALARM", "TRIGGER:-PT10M", "END:VALARM", "END:VEVENT", "END:VCALENDAR"]))' "$@"; }
receipt=$(ostrobar giver send calendar.add text/calendar "$(event_ics sent1 Ferry)"); expect "an event sent by another pill is added to the calendar" "${receipt#* }" "In the calendar"; sleep 1.5
expect "into the first calendar, under its own UID, with its reminder" "$(grep -c 'SUMMARY:Ferry\|TRIGGER:-PT10M' "$TEST_DIR/calendars/home/sent1.ics")" 2
second_receipt=$(ostrobar giver send calendar.add text/calendar "$(event_ics sent2 'Later ferry')"); sleep 1.5
expect "sent again: the same id, and it replaces the first" "${second_receipt%% *} $(ls "$TEST_DIR/calendars/home" | grep -c sent1) $(ls "$TEST_DIR/calendars/home" | grep -c sent2)" "${receipt%% *} 0 1"
expect "what became of it" "$(ostrobar giver state calendar.add "${receipt%% *}")" "$([ "$(date +%H)" -lt 16 ] && echo active || echo done)"
day_start=$(date -d 'today 00:00' +%s000); day_end=$(date -d 'tomorrow 00:00' +%s000)
events_answer=$(ostrobar giver ask events "{\"from\": $day_start, \"to\": $day_end}"); echo "     $events_answer" | cut -c1-200
expect "the events question: today's" "$(echo "$events_answer" | grep -o '"title": "[^"]*"' | paste -sd,)" '"title": "Trip","title": "Meeting","title": "Dentist","title": "Later ferry","title": "New"'
expect "too long a question isn't answered" "$(ostrobar giver ask events "{\"from\": $day_start, \"to\": $((day_end + 40 * 86400000))}")" nothing
ostrobar giver withdraw calendar.add "${receipt%% *}" >/dev/null; sleep 1.5; expect "taken back: deleted" "$(ls "$TEST_DIR/calendars/home" | grep -c sent2)" 0
echo slow >"$TEST_DIR/mode"; runs_before=$(khal_run_count); sed -i 's/"rows": 12/"rows": 13/' "$CONFIG"; for _ in $(seq 20); do [ "$(khal_run_count)" -gt "$runs_before" ] && break; sleep 0.1; done; sleep 1; echo ok >"$TEST_DIR/mode"
receipt=$(ostrobar giver send calendar.add text/calendar "$(event_ics sent3 Tram)"); expect "added while the calendars are being read" "$([ "$(khal_run_count)" -gt "$runs_before" ] && echo reading) ${receipt#* }" "reading In the calendar"
sleep 5; ostrobar calendar open >/dev/null; sleep 1; expect "it's shown, though that reading began before it" "$(focused_details | grep -c 'Tram')" 1; press_key $ESC $ESC; ostrobar giver withdraw calendar.add "${receipt%% *}" >/dev/null; sleep 1.5

echo "== an event's place, when to leave, where it goes"
ostrobar calendar open >/dev/null; sleep 0.8; : >"$MESSAGE_LOG"
press_key $RIGHT $RIGHT $RIGHT $RIGHT $ENTER; echo "     $(move_focus_to 'Concert')"; press_key $ENTER; sleep 2; screenshot Virtual-1 calendar-around
expect "its place searched, near the bar's" "$(grep -c 'photon.komoot.io/api/?q=Main%20street%201&limit=1&lat=59.3&lon=18.1&lang=en' "$TEST_DIR/asked")" 1
expect "when to leave, asked from home" "$(grep -c '^asked leave-by .*"arrive": '"$CONCERT_START"'.*"modes": \["transit"\]' "$MESSAGE_LOG")" 1
echo "     $(move_focus_to 'The good' $TAB)"; press_key $SPACE; sleep 0.8
expect "a reminder when it's time to go" "$(grep -c 'taker.good from calendar: text/calendar .*UID:concert-leave.*TRIGGER:-PT30M' <<<"$(tr -d '\r\n' <"$MESSAGE_LOG")")" 1
echo "     $(move_focus_to 'The show' $TAB)"; press_key $SPACE; sleep 0.8; screenshot Virtual-1 calendar-sent
expect "an event's place is sent to the map" "$(grep -c 'taker.show from calendar: geo geo:59.33,18.07?q=Main%20street%201' "$MESSAGE_LOG")" 1
printf '#!/bin/sh\necho "$*" >>"%s/notified"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; touch "$MESSAGE_LOG.refuse"; press_key $SPACE; sleep 0.8; expect "refused: that's told" "$(grep -c "The show: it wasn't sent. Try again." "$TEST_DIR/notified")" 1; rm "$MESSAGE_LOG.refuse"
ostrobar calendar open >/dev/null; sleep 0.3; expect "an event's place is searched for only once" "$(grep -c 'q=Main%20street%201&' "$TEST_DIR/asked")" 1
press_key $ESC $ESC
# In another language, the text for sending things to the pill has the pill's name in that language
write_config <<<"$(sed 's/"language": "en"/"language": "sv"/' "$CONFIG")"; sleep 1.6; expect "its name for the others, in the new language" "$(ostrobar giver labels text/calendar | grep -o Kalender)" Kalender

echo "== its set-up, with the real khal"
mkdir "$TEST_DIR/new"; printf 'Make\ty\nEnter to stop here\t3\nA name\tMy days\n' >"$TEST_DIR/answers"
run_setup() { env -u VDIRSYNCER_CONFIG HOME="$TEST_DIR/new" XDG_CONFIG_HOME="$TEST_DIR/new/.config" XDG_DATA_HOME="$TEST_DIR/new/.local/share" XDG_STATE_HOME="$TEST_DIR/new/.state" LANG=C.UTF-8 timeout 60 python3 "$REPO/tests/vm/answers.py" "$TEST_DIR/answers" "$REPO/target/release/ostrobar-setup" --pill calendar | tr -d '\r' >"$TEST_DIR/set-up"; }
run_setup; expect "khal reads what it made" "$(grep '^khal sees' "$TEST_DIR/set-up")" "khal sees 1 calendar: My days. The pill shows it."
grep -q 'khal sees' "$TEST_DIR/set-up" || tail -8 "$TEST_DIR/set-up"
grep -iE "refused|warn|error" "$BAR_LOG" | grep -v khal | head; echo "$FAILED_COUNT failed"
