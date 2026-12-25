# bash tests/vm/departures.sh: the departures pill: what it asks for and when, the board, another stop, a trip. The provider is a stand-in:
# nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/asked"; : >"$TEST_DIR/opened"; echo ok >"$TEST_DIR/mode"
# A stand-in for curl. Each request is written to $TEST_DIR/asked. $TEST_DIR/mode is ok or away
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
cat >"$TEST_DIR/config.\$\$"; grep -E '^(url|user-agent)' "$TEST_DIR/config.\$\$" >>"$TEST_DIR/asked"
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
            "state": "EXPECTED", "stop_area": {"name": "Slussen" if "9192" in url else "T-Centralen"}, "stop_point": {"designation": "3"}, **extra}
if "/departures" in url:
    # The same departures are given each time.
    try: now = dt.datetime.fromisoformat(open(test_dir + "/began").read())
    except OSError: open(test_dir + "/began", "w").write(now.isoformat())
    answer = {"departures": [departure("19", "METRO", "Åkeshov", 1, 3.5), departure("19", "METRO", "Skarpnäck", 2, 9.5, 4), departure("13", "METRO", "Norsborg", 1, 12.5, state="CANCELLED"),
                          departure("43", "TRAIN", "Bålsta", 1, 14.5, deviations=[{"message": "Short trains"}]), departure("4", "BUS", "Gullmarsplan", 1, 16.5), departure("7", "TRAM", "Waldemarsudde", 1, 20.5)]
                         + [departure("19", "METRO", "Åkeshov", 1, 25.5 + 5 * i) for i in range(12)],
           "stop_deviations": [{"message": "The lift is out of order"}]}
    if open(test_dir + "/mode").read().strip() == "left": del answer["departures"][4]
    # This has as many lines as the real Slussen.
    if "9192" in url: answer["departures"] += [departure(str(number), "BUS", "Nacka", 1, 6.5 + i) for i, number in enumerate([2, 3, *range(53, 58), *range(191, 197), *range(401, 434)])] + [departure("82", "SHIP", "Allmänna gränd", 1, 8.5)]
elif "/stop-finder" in url:
    stop_entry = lambda name, number, product_classes: {"type": "stop", "id": f"909100100000{number}", "name": f"Stockholm, {name}", "productClasses": product_classes, "properties": {"stopId": str(18000000 + number), "mainLocality": "Stockholm"}}
    answer = {"locations": [stop_entry("Slussen", 9192, [2, 5]), stop_entry("Slussen kaj", 1442, [9])]}
else:
    leg = lambda origin, destination, departs, arrives, line, product_class: {"origin": {"name": origin, "departureTimePlanned": utc_time(departs)}, "destination": {"name": destination, "arrivalTimePlanned": utc_time(arrives)}, "transportation": {"number": line, "product": {"class": product_class}}}
    answer = {"journeys": [{"legs": [leg("T-Centralen", "Slussen", minutes, minutes + 4, "14", 2), leg("Slussen", "Slussen", minutes + 4, minutes + 8, "", 100), leg("Slussen", "Nacka", minutes + 9, minutes + 30, "474", 5)]} for minutes in (10.5, 25.5, 80.5)]}
print(json.dumps(answer), end="\n200")
P
rm "$TEST_DIR/config.\$\$"
C
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/systemd-run"
printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; : >"$TEST_DIR/said"
export MESSAGE_LOG=$TEST_DIR/heard; : >"$MESSAGE_LOG"
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
request_count() { grep -c "^url.*$1" "$TEST_DIR/asked"; }
last_request() { grep '^url' "$TEST_DIR/asked" | tail -1; }
saved_value() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2]))' "$(find "$TEST_DIR/state" -name departures.json)" "$1"; }
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"
write_config <<<'{ "bar": { "left": ["clock", "departures"], "right": ["giver", "taker"] }, "extras": { "departures.trip": true, "taker.good": true, "taker.show": true } }'; start_bar; record_focus

echo "== the tab, and what's asked for"
expect "the home stop's board, once" "$(request_count sites/9001/departures)" 1; expect "it says who asks" "$(grep -c 'user-agent = "ostrobar-departures/[0-9.]* (+https://' "$TEST_DIR/asked")" 1
ostrobar bar navTo departures >/dev/null; sleep 0.6; echo "     $(focused)"
expect "the next one that can be made, in words" "$(focused | grep -cE '^button: Departures: 19 towards Skarpnäck, in 13 minutes, leave in [78] minutes')" 1; screenshot Virtual-1 departures-tab

echo "== the card"
press_key $ENTER; sleep 0.5; screenshot Virtual-1 departures-card; expect "a new board isn't asked for again" "$(request_count departures)" 1
expect "on the stop" "$(focused)" "label: Stop: T-Centralen"
move_focus_to "Norsborg" >/dev/null; expect "a cancelled one" "$(focused | grep -c '13 towards Norsborg, Cancelled')" 1
move_focus_to "Bålsta" >/dev/null; expect "a departure's description has its track and disruption" "$(focused_description | grep -c 'track 3, Short trains$')" 1
press_key $ESC; ostrobar departures toggle; sleep 0.6; move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.4; expect "the lines unfold, the keyboard stays" "$(focused)" "button: All lines"
press_key $TAB $TAB; expect "Tab: past the walk, on the first of them" "$(focused)" "toggle button: All"; press_key $DOWN; move_focus_to ": 19 \*\|: 19$" $RIGHT; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-line; expect "a line, kept" "$(saved_value lines)" "['19']"
expect "the keyboard's still on it" "$(focused | grep -c ': 19')" 1
press_key $ESC; sleep 0.4; expect "Esc folds them, back on the line" "$(focused)" "button: Line 19"
move_focus_to "Both ways" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to ": Both ways" $TAB >/dev/null; [[ "$(focused)" == toggle* ]] || { press_key $TAB; move_focus_to "toggle button: Both ways" $TAB >/dev/null; }; move_focus_to "Åkeshov" $RIGHT >/dev/null; screenshot Virtual-1 departures-direction; press_key $SPACE; sleep 0.4; expect "the chosen direction is saved" "$(saved_value direction)" 1; expect "folded by it, back on it" "$(focused)" "button: towards Åkeshov"
move_focus_to "Walk to the stop: 5" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to "Walk to the stop: 5 minutes, more" $TAB >/dev/null; press_key $SPACE $SPACE; screenshot Virtual-1 departures-walk; expect "the changed walking time is saved" "$(saved_value walk)" 7; expect "still on it" "$(focused | grep -c 'more')" 1; press_key $ESC; sleep 0.3
ostrobar departures refresh; sleep 0.8; expect "asked for when told to" "$(request_count departures)" 2

press_key $ESC; ostrobar departures toggle; sleep 0.6; expect "folded, the next time" "$(move_focus_to ': All' $TAB | grep -c 'All$')" 0; move_focus_to "Line 19" $TAB >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to ": All$" $TAB >/dev/null; press_key $SPACE; sleep 0.4; expect "all lines again" "$(saved_value lines)" "[]"; press_key $ESC; sleep 0.3; move_focus_to "Waldemarsudde, in" >/dev/null; focused_before=$(focused)
echo left >"$TEST_DIR/mode"; ostrobar departures refresh; sleep 0.8; screenshot Virtual-1 departures-left; expect "one leaves: the keyboard's where it was" "$(focused)" "$focused_before"
press_key $UP; move_focus_to "Gullmarsplan" $UP >/dev/null; expect "and it's said to have left" "$(focused | grep -c '4 towards Gullmarsplan, departed, ')" 1
press_key $ESC $ESC; ostrobar departures toggle; sleep 0.6; screenshot Virtual-1 departures-reopened; expect "the next time it's not there" "$(move_focus_to Gullmarsplan | grep -c departed)" 0; echo ok >"$TEST_DIR/mode"

echo "== another stop"
move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.4; press_key $ESC; sleep 0.4; expect "something was folded on this card" "$(focused) $(ostrobar bar pills | grep -c '"open":"full"')" "button: All lines 1"
move_focus_to "Search for a stop" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; echo "     $(focused)"; press_key $ENTER; take_announcements >/dev/null; ydotool type "slussen"; sleep 1.5; expect "the first one found is said" "$(take_announcements | grep -c 'Slussen, Stockholm')" 1; screenshot Virtual-1 departures-find
expect "asked for once it's typed" "$(request_count name_sf=)" 1; expect "by its name" "$(last_request | grep -c name_sf=slussen)" 1
press_key $ENTER; sleep 1; screenshot Virtual-1 departures-slussen; expect "the chosen stop's departures are fetched" "$(request_count sites/9192/departures)" 1; expect "on the stop" "$(focused)" "label: Stop: Slussen"
expect "with all its lines" "$(saved_value lines)" "[]"; expect "the home stop's the same" "$(config_value bar | grep -c 9192)" 0
move_focus_to "All lines" $TAB >/dev/null; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-many; move_focus_to ": All$" $TAB >/dev/null; move_focus_to ": Metro" $DOWN >/dev/null; press_key $SPACE; sleep 0.5; screenshot Virtual-1 departures-kind; expect "a whole kind" "$(saved_value kind) $(saved_value lines)" "Metro []"; press_key $SPACE $ESC; sleep 0.4
move_focus_to "Use this as" "42+15" >/dev/null; press_key $SPACE; sleep 1.2; expect "now it's home" "$(config_value bar | grep -c '"id": "9192"')" 1; expect "and it isn't fetched for that" "$(request_count sites/9192/departures)" 1

echo "== a trip"
move_focus_to "Trip" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; move_focus_to "search for a stop\|To…\|entry: Trip\|text: Trip" $TAB >/dev/null; echo "     $(focused)"; press_key $ENTER; ydotool type "slu"; sleep 1.5; screenshot Virtual-1 departures-to; press_key $DOWN; echo "     $(focused)"; press_key $SPACE; sleep 1.2; screenshot Virtual-1 departures-trip
expect "the planner's asked once" "$(request_count /trips)" 1; expect "from now on" "$(last_request | grep -c itd_date)" 0; echo "     $(focused)"
move_focus_to " to [0-9:]*$"; expect "a trip in words" "$(focused_description | grep -cE '^leave in [23] minutes, 30 minutes, 1 change, 14, walk, 474')" 1
move_focus_to "Arrive" "42+15" >/dev/null; press_key $SPACE; sleep 1.5; expect "arriving by a time" "$(last_request | grep -c 'itd_trip_date_time_dep_arr=arr')" 1; screenshot Virtual-1 departures-arrive
expect "kept for next time" "$(saved_value recent | grep -c Slussen)" 1
move_focus_to "Trafiklab" $TAB >/dev/null; press_key $SPACE; sleep 0.3; expect "where it's from" "$(grep -c 'xdg-open https://www.trafiklab.se/' "$TEST_DIR/opened")" 1

echo "== reminders, and other pills"
press_key $ESC $ESC; ostrobar departures toggle; sleep 0.5; move_focus_to "Departures$\|Departures \*\|: Departures" "42+15" >/dev/null; press_key $SPACE; sleep 0.5
move_focus_to "Reminder: 43" $TAB; press_key $SPACE; sleep 0.8; screenshot Virtual-1 departures-bell; echo "     $(focused)"
expect "on the first choice" "$(focused)" "button: Reminder"
press_key $ESC; sleep 0.5; expect "Esc: back to the bell, none chosen" "$(focused | grep -c 'Reminder: 43')$(saved_value reminders)" '1[]'; press_key $SPACE; sleep 0.8; press_key $SPACE; sleep 0.5; expect "a notification, kept" "$(saved_value reminders | grep -c "'receipts': \[\]")" 1
expect "back on the bell" "$(focused | grep -c "Reminder: 43")" 1; press_key $SPACE; sleep 0.4; expect "and taken back" "$(saved_value reminders)" "[]"
press_key $SPACE; sleep 0.6; move_focus_to "The good" $TAB; press_key $SPACE; sleep 0.8; expect "sent as an event" "$(grep -c 'taker.good from departures: text/calendar BEGIN:VCALENDAR' "$MESSAGE_LOG")" 1; screenshot Virtual-1 departures-sent
move_focus_to "Reminder: 43" $TAB >/dev/null; press_key $SPACE; sleep 0.5; expect "taken back from there" "$(grep -c '^withdrawn' "$MESSAGE_LOG")" 1
press_key $ESC $ESC
expect "a place from another pill is taken" "$(ostrobar giver send departures.trip geo 'geo:59.3,18.1?q=The%20park' | grep -vc '^None \|^ostrobar: ')" 1; sleep 1.5; expect "is a trip" "$(request_count '/trips.*18%2E100000%3A59%2E300000')" 1; grep /trips "$TEST_DIR/asked" | tail -1; expect "the card's there" "$(ostrobar bar pills | grep -c '"open":"full"')" 1; screenshot Virtual-1 departures-place; press_key $ESC $ESC
leave_answer=$(ostrobar giver ask leave-by "{\"to\": \"geo:59.3,18.1\", \"arrive\": $(($(date +%s%3N) + 7200000)), \"modes\": [\"transit\"]}"); echo "     $leave_answer"; expect "when to leave" "$(echo "$leave_answer" | grep -c '"mode": "transit"')" 1

echo "== time to go"
python3 - "$(find "$TEST_DIR/state" -name departures.json)" <<'P'
import json, sys, time
saved = json.load(open(sys.argv[1])); saved["walk"] = 5
saved["reminders"] = [{"key": "x", "depart": int(time.time() * 1000) + 5 * 60000 + 5000, "label": "19 towards There", "receipts": []}]
json.dump(saved, open("/tmp/kept", "w"))
P
stop_bar; cp /tmp/kept "$(find "$TEST_DIR/state" -name departures.json)"; rm /tmp/kept; start_bar; sleep 5; expect "a notification says that it's time to go" "$(grep -c 'critical.*Time to go 19 towards There leaves .*(in 5 min)' "$TEST_DIR/said")" 1; expect "the reminder is shown only once, and then removed from the saved ones" "$(wc -l <"$TEST_DIR/said") $(saved_value reminders)" "1 []"; record_focus

echo "== with no answer"
echo away >"$TEST_DIR/mode"; ostrobar departures refresh; sleep 0.8; press_key $ESC $ESC; ostrobar departures toggle; sleep 0.5; move_focus_to "Departures" "42+15" >/dev/null; press_key $SPACE; sleep 0.4; screenshot Virtual-1 departures-offline; expect "the departures from before are still listed" "$(move_focus_to "Bålsta" | grep -c Bålsta)" 1
move_focus_to "offline" "42+15" >/dev/null; expect "the card says that it's offline" "$(focused | grep -c offline)" 1
expect "no words missing" "$(grep -c "isn't in languages" "$BAR_LOG")" 0; grep -iE 'warn|error|panick|refused|reported' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
