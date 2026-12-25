# bash tests/vm/providers.sh: the weather and the departures from the user's own programs: the two examples, and programs
# that fail, take too long or aren't there. No real service is asked: a request to one is written down and refused.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/opened"
printf '#!/bin/sh\ncat >/dev/null; echo asked >>"%s/requests"; echo "curl: (6) no" >&2; exit 6\n' "$TEST_DIR" >"$TEST_DIR/bin/curl"
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/systemd-run"
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
PROVIDERS_DIR=$TEST_DIR/config/ostrobar/providers; mkdir -p "$PROVIDERS_DIR"; cp -r "$REPO"/examples/providers/* "$PROVIDERS_DIR/"
# add_provider ID PILL SCRIPT: writes one more provider, as a shell script
add_provider() { mkdir -p "$PROVIDERS_DIR/$1"; echo "{ \"api\": 1, \"pill\": \"$2\", \"name\": \"The $1 one\" }" >"$PROVIDERS_DIR/$1/Provider.json"; printf '#!/bin/sh\n%s\n' "$3" >"$PROVIDERS_DIR/$1/provider"; chmod +x "$PROVIDERS_DIR/$1/provider"; }
add_provider silent weather 'exit 3'; add_provider faraway weather 'echo "{\"error\": \"no\", \"outside\": true}"'
add_provider stuck weather "echo \$\$ >>$TEST_DIR/stuck; sleep 300 & echo \$! >>$TEST_DIR/stuck; wait"
add_provider notrips departures "exec python3 $PROVIDERS_DIR/exampleDepartures/provider.py"
LOCATION_SETTING='"location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }'
# choose_providers WEATHER [DEPARTURES]: chooses these providers
choose_providers() { write_config <<<"{ \"bar\": { \"left\": [\"clock\", { \"weather\": { \"provider\": \"$1\" } }, { \"departures\": { \"provider\": \"${2:-exampleDepartures}\" } }], \"right\": [\"settings\"] }, $LOCATION_SETTING }"; sleep 2.2; }
close_and_read_tab() { press_key $ESC $ESC; tab_text "$1" 0.8; }

echo "== the examples"
choose_providers exampleWeather
start_bar; record_focus; sleep 1
expect "the example's weather is on the tab, with its temperature" "$(close_and_read_tab weather | grep -cE '^button: Weather: .*, [0-9]+°$')" 1
ostrobar bar focusPill weather >/dev/null; sleep 0.6; press_key $ENTER; sleep 0.6; screenshot Virtual-1 providers-weather
move_focus_to "Made-up data" $TAB >/dev/null; press_key $SPACE; sleep 0.3; expect "its credits open their page" "$(grep -c 'xdg-open https://github.com/ostropunk/ostrobar' "$TEST_DIR/opened")" 1; press_key $ESC $ESC
ostrobar departures toggle; sleep 0.8; move_focus_to "Search for a stop" $TAB >/dev/null; press_key $SPACE; sleep 0.4; press_key $ENTER; ydotool type "square"; sleep 1.8; screenshot Virtual-1 providers-stops; press_key $ENTER; sleep 1.5
screenshot Virtual-1 providers-board; expect "Enter chooses the stop that the example found" "$(focused)" "label: Stop: Market Square"
# The first tram may be leaving now, and then no minutes are said.
expect "the example's departures are listed" "$(move_focus_to '7 towards Windmill Hill, in ' | grep -c '7 towards Windmill Hill, in ')" 1
move_focus_to "Trip" "42+15" >/dev/null; press_key $SPACE; sleep 0.5; move_focus_to "search for a stop\|To…\|entry: Trip\|text: Trip" $TAB >/dev/null; press_key $ENTER; ydotool type "hill"; sleep 1.8; press_key $DOWN $SPACE; sleep 1.8; screenshot Virtual-1 providers-trip
expect "the example's trip is listed, with its length and lines" "$(move_focus_to ' to [0-9:]*$' >/dev/null; focused_description | grep -c '18 minutes, direct, 7, walk')" 1; press_key $ESC $ESC

echo "== one that can't plan trips"
choose_providers exampleWeather notrips; ostrobar departures toggle; sleep 0.8; screenshot Virtual-1 providers-notrips
expect "there is no page for them" "$(move_focus_to '^toggle button: Trip' $TAB | grep -c 'Trip')" 0; press_key $ESC $ESC
echo '{ "api": 1, "pill": "departures", "trips": true }' >"$PROVIDERS_DIR/notrips/Provider.json"; sleep 4; ostrobar departures toggle; sleep 0.8
expect "until its file says that it can" "$(move_focus_to '^toggle button: Trip' $TAB | grep -c 'Trip')" 1; press_key $ESC $ESC
choose_providers exampleWeather nobus; expect "one that isn't there" "$(wait_until "ostrobar config problems | grep -c 'service .nobus. doesn.t exist'" 1)" 1
add_provider nobus departures "exec python3 $PROVIDERS_DIR/exampleDepartures/provider.py"; sleep 4; ostrobar departures toggle; sleep 1; press_key $ESC $ESC; expect "is found when it comes" "$(ostrobar config problems | grep -c nobus)" 0

echo "== what goes wrong"
for provider_case in silent:"The silent one can't be reached" faraway:"The faraway one has no forecast for Teststad" nosuch:"nosuch can't be reached"; do
    choose_providers "${provider_case%%:*}"; expect "the tab says that the weather service can't be reached (${provider_case%%:*})" "$(close_and_read_tab weather | grep -c "${provider_case#*:}")" 1
done
expect "a misspelled one is under ⚠" "$(ostrobar config problems | grep -c 'The weather service "nosuch" doesn.t exist')" 1
expect "why is in the log" "$(grep -c 'silent: it ended with' "$BAR_LOG" | sed 's/[1-9][0-9]*/yes/') $(grep -c 'nosuch' "$BAR_LOG" | sed 's/[1-9][0-9]*/yes/')" "yes yes"
expect_none "the bar's position isn't in the log" '10\.5|20\.25' "$CONFIG" "$BAR_LOG"
add_provider nosuch weather "exec python3 $PROVIDERS_DIR/exampleWeather/provider.py"; sleep 3; choose_providers exampleWeather; choose_providers nosuch; sleep 1
expect "it's found as soon as it's there" "$(close_and_read_tab weather | grep -cE ', [0-9]+°$')" 1; expect "and no longer a mistake" "$(ostrobar config problems | grep -c nosuch)" 0
choose_providers stuck; expect "one that takes too long is waited for" "$(close_and_read_tab weather | grep -c 'Loading\|Getting\|…')" 1
stuck_pids=$(cat "$TEST_DIR/stuck"); expect "it runs meanwhile, and so does what it started" "$(($(running_count $stuck_pids) >= 2))" 1; sleep 20
expect "and then stopped, with what it started" "$(running_count $stuck_pids)" 0
expect "the card says so" "$(close_and_read_tab weather | grep -c "The stuck one can't be reached")" 1

echo "== choosing one"
choose_providers exampleWeather; expect_none "nothing is wrong" exampleWeather "$CONFIG" <(ostrobar config problems)
ostrobar bar focusPill weather >/dev/null; sleep 0.6; press_key $ENTER; sleep 0.5; move_focus_to "Change place" $TAB >/dev/null; press_key $SPACE; sleep 0.8; screenshot Virtual-1 providers-choose
expect "it's in the list of services" "$(move_focus_to 'Example weather' $TAB | grep -c 'Example weather')" 1; press_key $ESC $ESC
expect "no real service was asked" "$(wc -l <"$TEST_DIR/requests")" 0; curl </dev/null 2>/dev/null; expect "and the test would have noticed it" "$(wc -l <"$TEST_DIR/requests")" 1
finish 'departures: .*nobus' 'weather: .*nosuch' 'weather: faraway: no$' 'weather: silent: it ended with' 'weather: stuck: there was no answer'
