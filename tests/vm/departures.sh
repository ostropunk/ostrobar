# bash tests/vm/departures.sh: the departures pill: what it asks for and when, the board, another stop, a trip. The provider is a stand-in:
# nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/opened"; echo ok >"$TEST_DIR/mode"
# A stand-in for curl. Each request is written to $TEST_DIR/requests. $TEST_DIR/mode is ok or away
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
cat >"$TEST_DIR/config.\$\$"; grep -E '^(url|user-agent)' "$TEST_DIR/config.\$\$" >>"$TEST_DIR/requests"
[ "\$(cat "$TEST_DIR/mode")" = away ] && { echo "curl: (6) no" >&2; exit 6; }
python3 - "$TEST_DIR/config.\$\$" <<'P'
import datetime as dt, json, sys
from zoneinfo import ZoneInfo
url = next(line for line in open(sys.argv[1]) if line.startswith("url"))
now = dt.datetime.now(dt.timezone.utc)
test_dir = "$TEST_DIR"
local_time = lambda minutes: (now + dt.timedelta(minutes=minutes)).astimezone(ZoneInfo("Europe/Stockholm")).strftime("%Y-%m-%dT%H:%M:%S")
utc_time = lambda minutes: (now + dt.timedelta(minutes=minutes)).strftime("%Y-%m-%dT%H:%M:%SZ")
def departure(line, mode, destination, direction_code, minutes, minutes_late=0, **extra):
    return {"line": {"designation": line, "transport_mode": mode}, "destination": destination, "direction": destination, "direction_code": direction_code, "scheduled": local_time(minutes), "expected": local_time(minutes + minutes_late),
            "state": "EXPECTED", "stop_area": {"name": "Provbyn" if "9998" in url else "Testby C"}, "stop_point": {"designation": "3"}, **extra}
if "/departures" in url:
    # The same departures are given each time.
    try: now = dt.datetime.fromisoformat(open(test_dir + "/began").read())
    except OSError: open(test_dir + "/began", "w").write(now.isoformat())
    answer = {"departures": [departure("18", "METRO", "Åttabyn", 1, 3.5), departure("18", "METRO", "Provnäset", 2, 9.5, 4), departure("14", "METRO", "Testborg", 1, 12.5, state="CANCELLED"),
                          departure("90", "TRAIN", "Övningsby", 1, 14.5, deviations=[{"message": "Short trains"}]), departure("95", "BUS", "Exempelplan", 1, 16.5), departure("97", "TRAM", "Påhittsudde", 1, 20.5)]
                         + [departure("18", "METRO", "Åttabyn", 1, 25.5 + 5 * i) for i in range(12)],
           "stop_deviations": [{"message": "The lift is out of order"}]}
    if open(test_dir + "/mode").read().strip() == "left": del answer["departures"][4]
    # This stop has many lines.
    if "9998" in url: answer["departures"] += [departure(str(number), "BUS", "Yttertest", 1, 6.5 + i) for i, number in enumerate(range(501, 547))] + [departure("88", "SHIP", "Exempelkajen", 1, 8.5)]
elif "/stop-finder" in url:
    stop_entry = lambda name, number, product_classes: {"type": "stop", "id": f"909100100000{number}", "name": f"Teststad, {name}", "productClasses": product_classes, "properties": {"stopId": str(18000000 + number), "mainLocality": "Teststad"}}
    answer = {"locations": [stop_entry("Provbyn", 9998, [2, 5]), stop_entry("Provbyn kaj", 1234, [9])]}
else:
    # A trip of 30 minutes every quarter of an hour, and the first one leaves 10.5 minutes after the first question. Like SL, this gives
    # at most three for each question.
    try: now = dt.datetime.fromisoformat(open(test_dir + "/first-trip-question").read())
    except OSError: open(test_dir + "/first-trip-question", "w").write(now.isoformat())
    from urllib.parse import parse_qs, urlparse
    query = parse_qs(urlparse(url.split('"')[1]).query)
    trips = [10.5 + 15 * i for i in range(14)]
    chosen = trips[:3]
    if "itd_date" in query:
        wanted = dt.datetime.strptime(query["itd_date"][0] + query["itd_time"][0], "%Y%m%d%H%M").replace(tzinfo=ZoneInfo("Europe/Stockholm"))
        wanted = (wanted - now).total_seconds() / 60
        is_arrival = query["itd_trip_date_time_dep_arr"][0] == "arr"
        chosen = [minutes for minutes in trips if minutes + 30 <= wanted][-3:] if is_arrival else [minutes for minutes in trips if minutes >= wanted][:3]
    leg = lambda origin, destination, departs, arrives, line, product_class: {"origin": {"name": origin, "departureTimePlanned": utc_time(departs)}, "destination": {"name": destination, "arrivalTimePlanned": utc_time(arrives)}, "transportation": {"number": line, "product": {"class": product_class}}}
    answer = {"journeys": [{"legs": [leg("Testby C", "Provbyn", minutes, minutes + 4, "17", 2), leg("Provbyn", "Provbyn", minutes + 4, minutes + 8, "", 100), leg("Provbyn", "Yttertest", minutes + 9, minutes + 30, "900", 5)]} for minutes in chosen]}
print(json.dumps(answer), end="\n200")
P
rm "$TEST_DIR/config.\$\$"
C
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/systemd-run"
printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; : >"$TEST_DIR/notifications"
export MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
request_count() { grep -c "^url.*$1" "$TEST_DIR/requests"; }
first_request() { grep "^url.*$1" "$TEST_DIR/requests" | head -1; }
last_request() { grep '^url' "$TEST_DIR/requests" | tail -1; }
saved_value() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2]))' "$(find "$TEST_DIR/state" -name departures.json)" "$1"; }
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"
write_config <<<'{ "bar": { "left": ["clock", { "departures": { "stop": { "provider": "sl", "id": "9999", "plannerId": "9091001000009999", "name": "Testby C" } } }], "right": ["giver", "taker"] }, "extras": { "departures.trip": true, "taker.good": true, "taker.show": true } }'; start_bar; record_focus

echo "== the tab, and what's asked for"
expect "the home stop's board, once" "$(request_count sites/9999/departures)" 1; expect "it says who asks" "$(grep -c 'user-agent = "ostrobar-departures/[0-9.]* (+https://' "$TEST_DIR/requests")" 1
ostrobar bar focusPill departures >/dev/null; sleep 0.6; echo "     $(focused)"
expect "the next one that can be made, in words" "$(focused | grep -cE '^button: Departures: 18 towards Provnäset, in 13 minutes, leave in [78] minutes')" 1; screenshot Virtual-1 departures-tab

echo "== the card"
press_key $ENTER; sleep 0.5; screenshot Virtual-1 departures-card; expect "a new board isn't asked for again" "$(request_count departures)" 1
expect "on the stop" "$(focused)" "label: Stop: Testby C"
move_focus_to "Testborg" >/dev/null; expect "a cancelled one" "$(focused | grep -c '14 towards Testborg, Cancelled')" 1
move_focus_to "Övningsby" >/dev/null; expect "a departure's description has its track and disruption" "$(focused_description | grep -c 'track 3, Short trains$')" 1
press_key $ESC; ostrobar departures toggle; sleep 0.6; move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.4; expect "the lines unfold, the keyboard stays" "$(focused)" "button: All lines"
press_key $TAB $TAB; expect "Tab: past the walk, on the first of them" "$(focused)" "toggle button: All"; press_key $DOWN; move_focus_to ": 18 \*\|: 18$" $RIGHT; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-line; expect "a line, kept" "$(saved_value lines)" "['18']"
expect "the keyboard's still on it" "$(focused | grep -c ': 18')" 1
press_key $ESC; sleep 0.4; expect "Esc folds them, back on the line" "$(focused)" "button: Line 18"
move_focus_to "Both ways" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to ": Both ways" $TAB >/dev/null; [[ "$(focused)" == toggle* ]] || { press_key $TAB; move_focus_to "toggle button: Both ways" $TAB >/dev/null; }; move_focus_to "Åttabyn" $RIGHT >/dev/null; screenshot Virtual-1 departures-direction; press_key $SPACE; sleep 0.4; expect "the chosen direction is saved" "$(saved_value direction)" 1; expect "folded by it, back on it" "$(focused)" "button: towards Åttabyn"
move_focus_to "Walk to the stop: 5" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to "Walk to the stop: 5 minutes, more" $TAB >/dev/null; press_key $SPACE $SPACE; screenshot Virtual-1 departures-walk; expect "the changed walking time is saved" "$(saved_value walkMinutes)" 7; expect "still on it" "$(focused | grep -c 'more')" 1; press_key $ESC; sleep 0.3
ostrobar departures refresh; sleep 0.8; expect "asked for when told to" "$(request_count departures)" 2

press_key $ESC; ostrobar departures toggle; sleep 0.6; expect "folded, the next time" "$(move_focus_to ': All' $TAB | grep -c 'All$')" 0; move_focus_to "Line 18" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to ": All$" $TAB >/dev/null; press_key $SPACE; sleep 0.4; expect "all lines again" "$(saved_value lines)" "[]"; press_key $ESC; sleep 0.3; move_focus_to "Påhittsudde, in" >/dev/null; # A minute may pass meanwhile, so the minutes don't count.
focused_departure() { focused | sed -E "s/in [0-9]+ minutes?/in some minutes/g"; }; focused_before=$(focused_departure)
echo left >"$TEST_DIR/mode"; ostrobar departures refresh; sleep 0.8; screenshot Virtual-1 departures-left; expect "one leaves: the keyboard's where it was" "$(focused_departure)" "$focused_before"
press_key $UP; move_focus_to "Exempelplan" $UP >/dev/null; expect "and it's said to have left" "$(focused | grep -c '95 towards Exempelplan, departed, ')" 1
press_key $ESC $ESC; ostrobar departures toggle; sleep 0.6; screenshot Virtual-1 departures-reopened; expect "the next time it's not there" "$(move_focus_to Exempelplan | grep -c departed)" 0; echo ok >"$TEST_DIR/mode"

echo "== another stop"
move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.4; press_key $ESC; sleep 0.4; expect "something was folded on this card" "$(focused) $(ostrobar bar pills | grep -c '"open":"full"')" "button: All lines 1"
move_focus_to "Search for a stop" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; echo "     $(focused)"; press_key $ENTER; take_announcements >/dev/null; ydotool type "provbyn"; sleep 1.5; expect "the first one found is said" "$(take_announcements | grep -c 'Provbyn, Teststad')" 1; screenshot Virtual-1 departures-find
expect "asked for once it's typed" "$(request_count name_sf=)" 1; expect "by its name" "$(last_request | grep -c name_sf=provbyn)" 1
press_key $ENTER; sleep 1; screenshot Virtual-1 departures-provbyn; expect "the chosen stop's departures are fetched" "$(request_count sites/9998/departures)" 1; expect "on the stop" "$(focused)" "label: Stop: Provbyn"
expect "with all its lines" "$(saved_value lines)" "[]"; expect "the home stop's the same" "$(config_value bar | grep -c 9998)" 0
move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-many; move_focus_to ": All$" $TAB >/dev/null; move_focus_to ": Metro" $DOWN >/dev/null; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-kind; expect "a whole kind" "$(saved_value mode) $(saved_value lines)" "Metro []"; press_key $SPACE $ESC; sleep 0.4
move_focus_to "Use this as" "42+15" >/dev/null; press_key $SPACE; sleep 1.2; expect "now it's home" "$(config_value bar | grep -c '"id": "9998"')" 1; expect "and it isn't fetched for that" "$(request_count sites/9998/departures)" 1

echo "== a trip"
move_focus_to "Trip" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to "search for a stop\|To…\|entry: Trip\|text: Trip" $TAB >/dev/null; echo "     $(focused)"; press_key $ENTER; ydotool type "prov"; sleep 1.5; screenshot Virtual-1 departures-to; press_key $DOWN; echo "     $(focused)"; press_key $SPACE; sleep 1.2; screenshot Virtual-1 departures-trip
expect "the planner's asked twice, since it gives three at a time" "$(request_count /trips)" 2; expect "from now on" "$(first_request /trips | grep -c itd_date)" 0; expect "and then from the last one on" "$(last_request | grep -c 'itd_date=.*itd_trip_date_time_dep_arr=dep')" 1; echo "     $(focused)"
move_focus_to " to [0-9:]*$"; expect "a trip in words" "$(focused_description | grep -cE '^leave in [23] minutes, 30 minutes, 1 change, 17, walk, 900')" 1
move_focus_to "Later trips"; expect "after the trips" "$(focused)" "button: Later trips"; screenshot Virtual-1 departures-before-later; take_announcements >/dev/null; press_key $SPACE; sleep 1.5; expect "the first of the later ones is said" "$(take_announcements | grep -cE ';[0-9:]+ to [0-9:]+$')" 1; screenshot Virtual-1 departures-later
expect "two more questions" "$(request_count /trips)" 4; expect "the keyboard's still on the button" "$(focused)" "button: Later trips"
press_key $UP; echo "     $(focused)"; move_focus_to "Later trips" >/dev/null; press_key $SPACE; sleep 1.2; press_key $SPACE; sleep 1.2; expect "there are no more" "$(take_announcements | grep -c 'No trips found')" 1; screenshot Virtual-1 departures-no-later
move_focus_to "Arrive" "42+15" >/dev/null; press_key $SPACE; sleep 1.5; expect "arriving by a time" "$(last_request | grep -c 'itd_date=.*itd_trip_date_time_dep_arr=arr')" 1; screenshot Virtual-1 departures-arrive
move_focus_to "Leave" "42+15" >/dev/null; press_key $SPACE; sleep 1.8; move_focus_to "Earlier trips" $TAB >/dev/null; expect "a button for earlier ones" "$(focused)" "button: Earlier trips"; screenshot Virtual-1 departures-leave; press_key $SPACE; sleep 1.2
expect "those that arrive before the first one" "$(last_request | grep -c 'dep_arr=arr')" 1; expect "the keyboard's still there" "$(focused)" "button: Earlier trips"; screenshot Virtual-1 departures-earlier
expect "kept for next time" "$(saved_value recent | grep -c Provbyn)" 1
move_focus_to "Trafiklab" $TAB >/dev/null; press_key $SPACE; sleep 0.3; expect "where it's from" "$(grep -c 'xdg-open https://www.trafiklab.se/' "$TEST_DIR/opened")" 1

echo "== reminders, and other pills"
press_key $ESC $ESC; ostrobar departures toggle; sleep 0.5; move_focus_to "Departures$\|Departures \*\|: Departures" "42+15" >/dev/null; press_key $SPACE; sleep 0.5
move_focus_to "Notification: 90" $TAB; press_key $SPACE; sleep 0.8; screenshot Virtual-1 departures-bell; echo "     $(focused)"
expect "on the first choice" "$(focused)" "button: Notification"
press_key $ESC; sleep 0.5; expect "Esc: back to the bell, none chosen" "$(focused | grep -c 'Notification: 90')$(saved_value reminders)" '1[]'; press_key $SPACE; sleep 0.8; press_key $SPACE; sleep 0.5; expect "a notification, kept" "$(saved_value reminders | grep -c "'receipts': \[\]")" 1
expect "back on the bell" "$(focused | grep -c "Notification: 90")" 1; press_key $SPACE; sleep 0.4; expect "and taken back" "$(saved_value reminders)" "[]"
press_key $SPACE; sleep 0.6; move_focus_to "The good" $TAB; press_key $SPACE; sleep 0.8; expect "sent as an event" "$(grep -c 'taker.good from departures: text/calendar BEGIN:VCALENDAR' "$MESSAGE_LOG")" 1; screenshot Virtual-1 departures-sent
move_focus_to "Notification: 90" $TAB >/dev/null; press_key $SPACE; sleep 0.5; expect "taken back from there" "$(grep -c '^withdrawn' "$MESSAGE_LOG")" 1
press_key $ESC $ESC
expect "a place from another pill is taken" "$(ostrobar giver send departures.trip geo 'geo:59.3,18.1?q=The%20park' | grep -vc '^None \|^ostrobar: ')" 1; sleep 1.5; expect "is a trip" "$(request_count '/trips.*18%2E100000%3A59%2E300000')" 2; grep /trips "$TEST_DIR/requests" | tail -1; expect "the card's there" "$(ostrobar bar pills | grep -c '"open":"full"')" 1; screenshot Virtual-1 departures-place; press_key $ESC $ESC
leave_answer=$(ostrobar giver ask leave-by "{\"to\": \"geo:59.3,18.1\", \"arrive\": $(($(date +%s%3N) + 7200000)), \"modes\": [\"transit\"]}"); echo "     $leave_answer"; expect "when to leave" "$(echo "$leave_answer" | grep -c '"mode": "transit"')" 1

echo "== time to go"
python3 - "$(find "$TEST_DIR/state" -name departures.json)" "$TEST_DIR/reminder-due" <<'P'
import json, sys, time
saved = json.load(open(sys.argv[1])); saved["walkMinutes"] = 5
saved["reminders"] = [{"key": "x", "depart": int(time.time() * 1000) + 5 * 60000 + 5000, "label": "18 towards There", "receipts": []}]
json.dump(saved, open(sys.argv[2], "w"))
P
stop_bar; cp "$TEST_DIR/reminder-due" "$(find "$TEST_DIR/state" -name departures.json)"; start_bar; sleep 5; expect "a notification says that it's time to go" "$(grep -c 'critical.*Time to go 18 towards There leaves .*(in 5 min)' "$TEST_DIR/notifications")" 1; expect "the reminder is shown only once, and then removed from the saved ones" "$(wc -l <"$TEST_DIR/notifications") $(saved_value reminders)" "1 []"; record_focus

echo "== with no answer"
echo away >"$TEST_DIR/mode"; ostrobar departures refresh; sleep 0.8; press_key $ESC $ESC; ostrobar departures toggle; sleep 0.5; move_focus_to "Departures" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; screenshot Virtual-1 departures-offline; expect "the departures from before are still listed" "$(move_focus_to "Övningsby" | grep -c Övningsby)" 1
move_focus_to "offline" "42+15" >/dev/null; expect "the card says that it's offline" "$(focused | grep -c offline)" 1
finish 'departures: SL: curl: \(6\) no'
