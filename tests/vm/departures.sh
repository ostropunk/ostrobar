# bash tests/vm/departures.sh: the departures pill: what it asks for and when, the board, another stop, a trip. The provider is a stand-in:
# nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir "$T/bin"; : >"$T/asked"; : >"$T/opened"; echo ok >"$T/mode"
# A stand-in for curl. Each request is written to $T/asked. $T/mode is ok or away
cat >"$T/bin/curl" <<C
#!/bin/sh
cat >"$T/config.\$\$"; grep -E '^(url|user-agent)' "$T/config.\$\$" >>"$T/asked"
[ "\$(cat "$T/mode")" = away ] && { echo "curl: (6) no" >&2; exit 6; }
python3 - "$T/config.\$\$" <<'P'
import datetime as dt, json, sys
from zoneinfo import ZoneInfo
url = next(l for l in open(sys.argv[1]) if l.startswith("url"))
now = dt.datetime.now(dt.timezone.utc)
state = "$T"
local = lambda m: (now + dt.timedelta(minutes=m)).astimezone(ZoneInfo("Europe/Stockholm")).strftime("%Y-%m-%dT%H:%M:%S")
utc = lambda m: (now + dt.timedelta(minutes=m)).strftime("%Y-%m-%dT%H:%M:%SZ")
def one(line, mode, to, code, at, late=0, **more):
    return {"line": {"designation": line, "transport_mode": mode}, "destination": to, "direction": to, "direction_code": code, "scheduled": local(at), "expected": local(at + late),
            "state": "EXPECTED", "stop_area": {"name": "Slussen" if "9192" in url else "T-Centralen"}, "stop_point": {"designation": "3"}, **more}
if "/departures" in url:
    # The same departures are given each time.
    try: now = dt.datetime.fromisoformat(open(state + "/began").read())
    except OSError: open(state + "/began", "w").write(now.isoformat())
    out = {"departures": [one("19", "METRO", "Åkeshov", 1, 3.5), one("19", "METRO", "Skarpnäck", 2, 9.5, 4), one("13", "METRO", "Norsborg", 1, 12.5, state="CANCELLED"),
                          one("43", "TRAIN", "Bålsta", 1, 14.5, deviations=[{"message": "Short trains"}]), one("4", "BUS", "Gullmarsplan", 1, 16.5), one("7", "TRAM", "Waldemarsudde", 1, 20.5)]
                         + [one("19", "METRO", "Åkeshov", 1, 25.5 + 5 * i) for i in range(12)],
           "stop_deviations": [{"message": "The lift is out of order"}]}
    if open(state + "/mode").read().strip() == "left": del out["departures"][4]
    # This has as many lines as the real Slussen.
    if "9192" in url: out["departures"] += [one(str(n), "BUS", "Nacka", 1, 6.5 + i) for i, n in enumerate([2, 3, *range(53, 58), *range(191, 197), *range(401, 434)])] + [one("82", "SHIP", "Allmänna gränd", 1, 8.5)]
elif "/stop-finder" in url:
    stop = lambda name, i, kinds: {"type": "stop", "id": f"909100100000{i}", "name": f"Stockholm, {name}", "productClasses": kinds, "properties": {"stopId": str(18000000 + i), "mainLocality": "Stockholm"}}
    out = {"locations": [stop("Slussen", 9192, [2, 5]), stop("Slussen kaj", 1442, [9])]}
else:
    leg = lambda a, b, at, to, line, kind: {"origin": {"name": a, "departureTimePlanned": utc(at)}, "destination": {"name": b, "arrivalTimePlanned": utc(to)}, "transportation": {"number": line, "product": {"class": kind}}}
    out = {"journeys": [{"legs": [leg("T-Centralen", "Slussen", at, at + 4, "14", 2), leg("Slussen", "Slussen", at + 4, at + 8, "", 100), leg("Slussen", "Nacka", at + 9, at + 30, "474", 5)]} for at in (10.5, 25.5, 80.5)]}
print(json.dumps(out), end="\n200")
P
rm "$T/config.\$\$"
C
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$T" >"$T/bin/systemd-run"
printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"; : >"$T/said"
export HEARD=$T/heard; : >"$HEARD"
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
asked() { grep -c "^url.*$1" "$T/asked"; }
last() { grep '^url' "$T/asked" | tail -1; }
kept() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2]))' "$(find "$T/state" -name departures.json)" "$1"; }
mkdir -p "$T/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$T/config/ostrobar/pills/"
config <<<'{ "bar": { "left": ["clock", "departures"], "right": ["giver", "taker"] }, "extras": { "departures.trip": true, "taker.good": true, "taker.show": true } }'; begin; listen

echo "== the tab, and what's asked for"
ok "the home stop's board, once" "$(asked sites/9001/departures)" 1; ok "it says who asks" "$(grep -c 'user-agent = "ostrobar-departures/[0-9.]* (+https://' "$T/asked")" 1
o bar navTo departures >/dev/null; sleep 0.6; echo "     $(on)"
ok "the next one that can be made, in words" "$(on | grep -cE '^button: Departures: 19 towards Skarpnäck, in 13 minutes, leave in [78] minutes')" 1; shot Virtual-1 departures-tab

echo "== the card"
key $ENTER; sleep 0.5; shot Virtual-1 departures-card; ok "a new board isn't asked for again" "$(asked departures)" 1
ok "on the stop" "$(on)" "label: Stop: T-Centralen"
reach "Norsborg" >/dev/null; ok "a cancelled one" "$(on | grep -c '13 towards Norsborg, Cancelled')" 1
reach "Bålsta" >/dev/null; ok "a disruption" "$(more | grep -c 'track 3, Short trains$')" 1
key $ESC; o departures toggle; sleep 0.6; reach "All lines" $TAB >/dev/null; key $SPACE; sleep 0.4; ok "the lines unfold, the keyboard stays" "$(on)" "button: All lines"
key $TAB $TAB; ok "Tab: past the walk, on the first of them" "$(on)" "toggle button: All"; key $DOWN; reach ": 19 \*\|: 19$" $RIGHT; key $SPACE; sleep 0.5; shot Virtual-1 departures-line; ok "a line, kept" "$(kept lines)" "['19']"
ok "the keyboard's still on it" "$(on | grep -c ': 19')" 1
key $ESC; sleep 0.4; ok "Esc folds them, back on the line" "$(on)" "button: Line 19"
reach "Both ways" $TAB >/dev/null; key $SPACE; sleep 0.4; reach ": Both ways" $TAB >/dev/null; [[ "$(on)" == toggle* ]] || { key $TAB; reach "toggle button: Both ways" $TAB >/dev/null; }; reach "Åkeshov" $RIGHT >/dev/null; shot Virtual-1 departures-direction; key $SPACE; sleep 0.4; ok "its direction" "$(kept direction)" 1; ok "folded by it, back on it" "$(on)" "button: towards Åkeshov"
reach "Walk to the stop: 5" $TAB >/dev/null; key $SPACE; sleep 0.4; reach "Walk to the stop: 5 minutes, more" $TAB >/dev/null; key $SPACE $SPACE; shot Virtual-1 departures-walk; ok "the walk" "$(kept walk)" 7; ok "still on it" "$(on | grep -c 'more')" 1; key $ESC; sleep 0.3
o departures refresh; sleep 0.8; ok "asked for when told to" "$(asked departures)" 2

key $ESC; o departures toggle; sleep 0.6; ok "folded, the next time" "$(reach ': All' $TAB | grep -c 'All$')" 0; reach "Line 19" $TAB >/dev/null; key $SPACE; sleep 0.4; reach ": All$" $TAB >/dev/null; key $SPACE; sleep 0.4; ok "all lines again" "$(kept lines)" "[]"; key $ESC; sleep 0.3; reach "Waldemarsudde, in" >/dev/null; was=$(on)
echo left >"$T/mode"; o departures refresh; sleep 0.8; shot Virtual-1 departures-left; ok "one leaves: the keyboard's where it was" "$(on)" "$was"
key $UP; reach "Gullmarsplan" $UP >/dev/null; ok "and it's said to have left" "$(on | grep -c '4 towards Gullmarsplan, departed, ')" 1
key $ESC $ESC; o departures toggle; sleep 0.6; shot Virtual-1 departures-reopened; ok "the next time it's not there" "$(reach Gullmarsplan | grep -c departed)" 0; echo ok >"$T/mode"

echo "== another stop"
reach "All lines" $TAB >/dev/null; key $SPACE; sleep 0.4; key $ESC; sleep 0.4; ok "something was folded on this card" "$(on) $(o bar pills | grep -c '"open":"full"')" "button: All lines 1"
reach "Search for a stop" "42+15" >/dev/null; key $SPACE; sleep 0.4; echo "     $(on)"; key $ENTER; announced >/dev/null; ydotool type "slussen"; sleep 1.5; ok "the first one found is said" "$(announced | grep -c 'Slussen, Stockholm')" 1; shot Virtual-1 departures-find
ok "asked for once it's typed" "$(asked name_sf=)" 1; ok "by its name" "$(last | grep -c name_sf=slussen)" 1
key $ENTER; sleep 1; shot Virtual-1 departures-slussen; ok "its board" "$(asked sites/9192/departures)" 1; ok "on the stop" "$(on)" "label: Stop: Slussen"
ok "with all its lines" "$(kept lines)" "[]"; ok "the home stop's the same" "$(says bar | grep -c 9192)" 0
reach "All lines" $TAB >/dev/null; key $SPACE; sleep 0.5; shot Virtual-1 departures-many; reach ": All$" $TAB >/dev/null; reach ": Metro" $DOWN >/dev/null; key $SPACE; sleep 0.5; shot Virtual-1 departures-kind; ok "a whole kind" "$(kept kind) $(kept lines)" "Metro []"; key $SPACE $ESC; sleep 0.4
reach "Use this as" "42+15" >/dev/null; key $SPACE; sleep 1.2; ok "now it's home" "$(says bar | grep -c '"id": "9192"')" 1; ok "and it isn't fetched for that" "$(asked sites/9192/departures)" 1

echo "== a trip"
reach "Trip" "42+15" >/dev/null; key $SPACE; sleep 0.4; reach "search for a stop\|To…\|entry: Trip\|text: Trip" $TAB >/dev/null; echo "     $(on)"; key $ENTER; ydotool type "slu"; sleep 1.5; shot Virtual-1 departures-to; key $DOWN; echo "     $(on)"; key $SPACE; sleep 1.2; shot Virtual-1 departures-trip
ok "the planner's asked once" "$(asked /trips)" 1; ok "from now on" "$(last | grep -c itd_date)" 0; echo "     $(on)"
reach " to [0-9:]*$"; ok "a trip in words" "$(more | grep -cE '^leave in [23] minutes, 30 minutes, 1 change, 14, walk, 474')" 1
reach "Arrive" "42+15" >/dev/null; key $SPACE; sleep 1.5; ok "arriving by a time" "$(last | grep -c 'itd_trip_date_time_dep_arr=arr')" 1; shot Virtual-1 departures-arrive
ok "kept for next time" "$(kept recent | grep -c Slussen)" 1
reach "Trafiklab" $TAB >/dev/null; key $SPACE; sleep 0.3; ok "where it's from" "$(grep -c 'xdg-open https://www.trafiklab.se/' "$T/opened")" 1

echo "== reminders, and other pills"
key $ESC $ESC; o departures toggle; sleep 0.5; reach "Departures$\|Departures \*\|: Departures" "42+15" >/dev/null; key $SPACE; sleep 0.5
reach "Reminder: 43" $TAB; key $SPACE; sleep 0.8; shot Virtual-1 departures-bell; echo "     $(on)"
ok "on the first choice" "$(on)" "button: Reminder"
key $ESC; sleep 0.5; ok "Esc: back to the bell, none chosen" "$(on | grep -c 'Reminder: 43')$(kept reminders)" '1[]'; key $SPACE; sleep 0.8; key $SPACE; sleep 0.5; ok "a notification, kept" "$(kept reminders | grep -c "'receipts': \[\]")" 1
ok "back on the bell" "$(on | grep -c "Reminder: 43")" 1; key $SPACE; sleep 0.4; ok "and taken back" "$(kept reminders)" "[]"
key $SPACE; sleep 0.6; reach "The good" $TAB; key $SPACE; sleep 0.8; ok "sent as an event" "$(grep -c 'taker.good from departures: text/calendar BEGIN:VCALENDAR' "$HEARD")" 1; shot Virtual-1 departures-sent
reach "Reminder: 43" $TAB >/dev/null; key $SPACE; sleep 0.5; ok "taken back from there" "$(grep -c '^withdrawn' "$HEARD")" 1
key $ESC $ESC
ok "a place from another pill" "$(o giver send departures.trip geo 'geo:59.3,18.1?q=The%20park' | grep -vc none)" 1; sleep 1.5; ok "is a trip" "$(asked '/trips.*18%2E100000%3A59%2E300000')" 1; grep /trips "$T/asked" | tail -1; ok "the card's there" "$(o bar pills | grep -c '"open":"full"')" 1; shot Virtual-1 departures-place; key $ESC $ESC
leave=$(o giver ask leave-by "{\"to\": \"geo:59.3,18.1\", \"arrive\": $(($(date +%s%3N) + 7200000)), \"modes\": [\"transit\"]}"); echo "     $leave"; ok "when to leave" "$(echo "$leave" | grep -c '"mode": "transit"')" 1

echo "== time to go"
python3 - "$(find "$T/state" -name departures.json)" <<'P'
import json, sys, time
kept = json.load(open(sys.argv[1])); kept["walk"] = 5
kept["reminders"] = [{"key": "x", "depart": int(time.time() * 1000) + 5 * 60000 + 5000, "label": "19 towards There", "receipts": []}]
json.dump(kept, open("/tmp/kept", "w"))
P
end; cp /tmp/kept "$(find "$T/state" -name departures.json)"; rm /tmp/kept; begin; sleep 5; ok "it's said" "$(grep -c 'critical.*Time to go 19 towards There leaves .*(in 5 min)' "$T/said")" 1; ok "once" "$(wc -l <"$T/said") $(kept reminders)" "1 []"; listen

echo "== with no answer"
echo away >"$T/mode"; o departures refresh; sleep 0.8; key $ESC $ESC; o departures toggle; sleep 0.5; reach "Departures" "42+15" >/dev/null; key $SPACE; sleep 0.4; shot Virtual-1 departures-offline
reach "offline" "42+15" >/dev/null; ok "what there was stays" "$(on | grep -c offline)" 1
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -iE 'warn|error|panick|refused|reported' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
