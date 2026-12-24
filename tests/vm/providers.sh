# bash tests/vm/providers.sh: the weather and the departures from the user's own programs: the two examples, and programs
# that fail, take too long or aren't there. No real service is asked: a request to one is written down and refused.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir "$T/bin"; : >"$T/asked"; : >"$T/opened"
printf '#!/bin/sh\ncat >/dev/null; echo asked >>"%s/asked"; echo "curl: (6) no" >&2; exit 6\n' "$T" >"$T/bin/curl"
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$T" >"$T/bin/systemd-run"
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
MINE=$T/config/ostrobar/providers; mkdir -p "$MINE"; cp -r "$REPO"/examples/providers/* "$MINE/"
# own ID PILL SCRIPT: writes one more provider, as a shell script
own() { mkdir -p "$MINE/$1"; echo "{ \"api\": 1, \"pill\": \"$2\", \"name\": \"The $1 one\" }" >"$MINE/$1/Provider.json"; printf '#!/bin/sh\n%s\n' "$3" >"$MINE/$1/provider"; chmod +x "$MINE/$1/provider"; }
own silent weather 'exit 3'; own faraway weather 'echo "{\"error\": \"no\", \"outside\": true}"'
own stuck weather "echo \$\$ >>$T/stuck; sleep 300 & echo \$! >>$T/stuck; wait"
own notrips departures "exec python3 $MINE/exampleDepartures/provider.py"
HERE='"location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }'
# with WEATHER [DEPARTURES]: chooses these providers
with() { config <<<"{ \"bar\": { \"left\": [\"clock\", { \"weather\": { \"provider\": \"$1\" } }, { \"departures\": { \"provider\": \"${2:-exampleDepartures}\" } }], \"right\": [\"settings\"] }, $HERE }"; sleep 2.2; }
tab() { key $ESC $ESC; o bar navTo "$1" >/dev/null; sleep 0.8; on; key $ESC; }

echo "== the examples"
with exampleWeather
begin; listen; sleep 1
ok "the weather" "$(tab weather | grep -cE '^button: Weather: .*, [0-9]+°$')" 1
o bar navTo weather >/dev/null; sleep 0.6; key $ENTER; sleep 0.6; shot Virtual-1 providers-weather
reach "Made-up data" $TAB >/dev/null; key $SPACE; sleep 0.3; ok "its credits open their page" "$(grep -c 'xdg-open https://github.com/ostropunk/ostrobar' "$T/opened")" 1; key $ESC $ESC
o departures toggle; sleep 0.8; reach "Search for a stop" $TAB >/dev/null; key $SPACE; sleep 0.4; key $ENTER; ydotool type "square"; sleep 1.8; shot Virtual-1 providers-stops; key $ENTER; sleep 1.5
shot Virtual-1 providers-board; ok "a stop" "$(on)" "label: Stop: Market Square"
ok "its board" "$(reach '7 towards Windmill Hill' | grep -c '7 towards Windmill Hill, in ')" 1
reach "Trip" "42+15" >/dev/null; key $SPACE; sleep 0.5; reach "search for a stop\|To…\|entry: Trip\|text: Trip" $TAB >/dev/null; key $ENTER; ydotool type "hill"; sleep 1.8; key $DOWN $SPACE; sleep 1.8; shot Virtual-1 providers-trip
ok "a trip" "$(reach ' to [0-9:]*$' >/dev/null; more | grep -c '18 minutes, direct, 7, walk')" 1; key $ESC $ESC

echo "== one that can't plan trips"
with exampleWeather notrips; o departures toggle; sleep 0.8; shot Virtual-1 providers-notrips
ok "there is no page for them" "$(reach '^toggle button: Trip' $TAB | grep -c 'Trip')" 0; key $ESC $ESC
echo '{ "api": 1, "pill": "departures", "trips": true }' >"$MINE/notrips/Provider.json"; sleep 4; o departures toggle; sleep 0.8
ok "until its file says that it can" "$(reach '^toggle button: Trip' $TAB | grep -c 'Trip')" 1; key $ESC $ESC
with exampleWeather nobus; ok "one that isn't there" "$(soon "o config problems | grep -c 'service .nobus. doesn.t exist'" 1)" 1
own nobus departures "exec python3 $MINE/exampleDepartures/provider.py"; sleep 4; o departures toggle; sleep 1; key $ESC $ESC; ok "is found when it comes" "$(o config problems | grep -c nobus)" 0

echo "== what goes wrong"
for one in silent:"The silent one can't be reached" faraway:"The faraway one" nosuch:"nosuch can't be reached"; do
    with "${one%%:*}"; ok "${one%%:*}" "$(tab weather | grep -c "${one#*:}")" 1
done
ok "a misspelled one is under ⚠" "$(o config problems | grep -c 'The weather service "nosuch" doesn.t exist')" 1
ok "why is in the log" "$(grep -c 'silent: it ended with' "$LOG" | sed 's/[1-9][0-9]*/yes/') $(grep -c 'nosuch' "$LOG" | sed 's/[1-9][0-9]*/yes/')" "yes yes"
ok "where isn't" "$(grep -cE '10\.5|20\.25' "$LOG")" 0
own nosuch weather "exec python3 $MINE/exampleWeather/provider.py"; sleep 3; with exampleWeather; with nosuch; sleep 1
ok "it's found as soon as it's there" "$(tab weather | grep -cE ', [0-9]+°$')" 1; ok "and no longer a mistake" "$(o config problems | grep -c nosuch)" 0
with stuck; ok "one that takes too long is waited for" "$(tab weather | grep -c 'Loading\|Getting\|…')" 1; sleep 20
ok "and then stopped, with what it started" "$(kill -0 $(cat "$T/stuck") 2>&1 | grep -vc 'No such process\|Processen finns inte')" 0
ok "the card says so" "$(tab weather | grep -c "The stuck one can't be reached")" 1

echo "== choosing one"
with exampleWeather; ok "nothing is wrong" "$(o config problems | grep -c exampleWeather)" 0
o bar navTo weather >/dev/null; sleep 0.6; key $ENTER; sleep 0.5; reach "Change place" $TAB >/dev/null; key $SPACE; sleep 0.8; shot Virtual-1 providers-choose
ok "it's in the list of services" "$(reach 'Example weather' $TAB | grep -c 'Example weather')" 1; key $ESC $ESC
ok "no real service was asked" "$(wc -l <"$T/asked")" 0
grep -iE 'warn|panick' "$LOG" | sort | uniq -c | head
echo "$BAD failed"
