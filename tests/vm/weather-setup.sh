# bash tests/vm/weather-setup.sh: another place and service, chosen in the weather's card with the keyboard and the mouse; what's written then, and when
# nothing is. The services, the place search and the keyring are stand-ins: nothing here touches a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir "$TEST_DIR/bin" "$TEST_DIR/keyring"; : >"$TEST_DIR/requests"
# A stand-in for curl. $TEST_DIR/mode is ok, away (for the search) or outside (for FMI)
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
curl_config=\$(cat); url=\$(echo "\$curl_config" | grep '^url'); echo "\$curl_config" | grep '^user-agent' >>"$TEST_DIR/agents"; echo "\$url" >>"$TEST_DIR/requests"; mode=\$(cat "$TEST_DIR/mode" 2>/dev/null)
case "\$mode \$url" in
    away*geocoding*) echo "curl: (6) no" >&2; exit 6 ;;
    *geocoding*name=Nothing*) printf '{"generationtime_ms": 0.3}\n200'; exit ;;
    *geocoding*) printf '{"results": [{"name": "Testby", "latitude": 60.17, "longitude": 24.94, "country_code": "FI", "country": "Finland", "admin1": "Nyland"}, {"name": "Testby", "latitude": 45.5, "longitude": 4.5, "country_code": "FR", "country": "France", "admin1": "Rhône"}]}\n200'; exit ;;
    outside*fmi*) printf 'OUT OF BOUNDS\n404'; exit ;;
esac
python3 - "\$url" <<'P'
import sys, time
start = int(time.time() // 3600) * 3600
hours = [start + i * 3600 for i in range(48)]
iso_time = lambda seconds: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(seconds))
if "fmi" in sys.argv[1]:
    element = lambda hour, name, value: f"<wfs:member><BsWfs:BsWfsElement><BsWfs:Time>{iso_time(hour)}</BsWfs:Time><BsWfs:ParameterName>{name}</BsWfs:ParameterName><BsWfs:ParameterValue>{value}</BsWfs:ParameterValue></BsWfs:BsWfsElement></wfs:member>"
    print("".join(element(hour, name, value) for hour in hours for name, value in [("Temperature", 7), ("WindSpeedMS", 2), ("WeatherSymbol3", 1)]), end="\n200")
elif "open-meteo" in sys.argv[1]:
    import json
    names = "temperature_2m relative_humidity_2m precipitation precipitation_probability weather_code wind_speed_10m wind_direction_10m wind_gusts_10m".split()
    print(json.dumps({"hourly": {"time": hours, **{name: [21 if name == "temperature_2m" else 0] * 48 for name in names}}}), end="\n200")
elif "met.no" in sys.argv[1]:
    import json
    forecast = {"instant": {"details": {"air_temperature": 3, "wind_speed": 1}}, "next_1_hours": {"summary": {"symbol_code": "clearsky_day"}, "details": {"precipitation_amount": 0}}}
    print(json.dumps({"properties": {"timeseries": [{"time": iso_time(hour), "data": forecast} for hour in hours]}}), end="\n200")
else:
    import json
    print(json.dumps({"timeSeries": [{"time": iso_time(hour), "data": {"air_temperature": -3, "wind_speed": 1, "symbol_code": 1}} for hour in hours]}), end="\n200")
P
C
cat >"$TEST_DIR/bin/secret-tool" <<K
#!/bin/sh
action=\$1; for account; do :; done
case \$action in
    lookup) [ -e "$TEST_DIR/locked" ] && exit 1; cat "$TEST_DIR/keyring/\$account" 2>/dev/null ;;
    store) [ -e "$TEST_DIR/locked" ] && exit 1; sleep 0.3; cat >"$TEST_DIR/keyring/\$account" ;;
    clear) rm -f "$TEST_DIR/keyring/\$account" ;;
esac
K
cat >"$TEST_DIR/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Service\ Collections) [ ! -e "$TEST_DIR/no-keyring" ]; exit ;; *Collection*) [ -e "$TEST_DIR/locked" ] && echo "b true" || echo "b false"; exit ;; *SearchItems*) ;; *) exec /usr/bin/busctl "\$@" ;; esac
[ -e "$TEST_DIR/no-keyring" ] && exit 1
for account; do :; done
if [ -e "$TEST_DIR/keyring/\$account" ]; then echo 'aoao 0 1 "/org/7"'; else echo 'aoao 0 0'; fi
B
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
# Go up to the line with the place, and to the start of it.
focus_place_line() { move_focus_to 'Change place\|Testby, FMI' $UP >/dev/null; focused | grep -q Change && press_key $LEFT; focused; }
request_count() { grep -c "$1" "$TEST_DIR/requests"; }
search_place() { ostrobar weather setup >/dev/null; sleep 0.8; wtype "$1"; press_key $ENTER; sleep 1; }
cat >"$TEST_DIR/first-config" <<'C'
// mine
{
    "bar": { "left": ["clock", { "weather": { "provider": "openmeteo", "model": "icon_seamless" } }] },   // two
    "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }
}
C
cp "$TEST_DIR/first-config" "$CONFIG"; start_bar; record_focus

echo "== with the keyboard"
ostrobar bar focusPill weather >/dev/null; sleep 0.5; press_key $ENTER; screenshot Virtual-1 setup-card; move_focus_to "label: Teststad" $UP >/dev/null; press_key $RIGHT $LEFT; sleep 1; screenshot Virtual-1 setup-place; expect "the ring's around the text" "$(python3 "$REPO/tests/vm/check_focus_ring.py" "$SCREENSHOT_DIR/setup-place.png" 440 455)" level; press_key $RIGHT; expect "the marker says what it is" "$(focused)" "button: Change place or service"
press_key $SPACE; sleep 0.5; screenshot Virtual-1 setup-start; expect "the keyboard's in the field" "$(focused)" "text: Place"; : >"$TEST_DIR/requests"
wtype "Test & by"; expect "nothing's sent as it's typed" "$(request_count url)" 0; press_key $ENTER; sleep 1; screenshot Virtual-1 setup-found
expect "it's sent as it is" "$(request_count '^url.*name=Test%20%26%20by&count=8&language=en')" 1
expect "two by that name, told apart" "$(move_focus_to Nyland)" "button: Testby, Nyland, Finland"; press_key $SPACE; sleep 1.2; screenshot Virtual-1 setup-picked
expect "the keyboard's on it" "$(focused)" "label: Testby, Nyland, Finland"; expect "the country's service is suggested" "$(move_focus_to 'Weather service' | grep -c 'Weather service: FMI (made for this country)')" 1; expect "and tried, there" "$(request_count 'fmi.fi.*latlon=60.1700,24.9400')" 1
expect "the card says that a forecast was found for the new place" "$(move_focus_to 'Forecast found')" "label: Forecast found: 7°, Clear sky"; expect "nothing's written yet" "$(cmp "$CONFIG" "$TEST_DIR/first-config" && echo same)$(ls "$TEST_DIR/keyring")" same
move_focus_to Save >/dev/null; expect "the keyboard reaches Save when the forecast was found" "$(focused) $(is_on_screen '^Save$')" "button: Save yes"; press_key $SPACE; sleep 1.5; screenshot Virtual-1 setup-saved
expect "the place is in the keyring" "$(config_value location) $(cat "$TEST_DIR/keyring/location")" '"keyring" {"name":"Testby","lat":60.17,"lon":24.94}'
expect "the service in the config, without the other's model" "$(config_value bar)" '{"left": ["clock", {"weather": {"provider": "fmi"}}]}'; expect "the comments are there" "$(grep -c '// mine\|// two' "$CONFIG")" 2
expect "the card's open, with the weather there" "$(ostrobar bar pills | grep -c '"open":"full"') $(focus_place_line)" "1 label: Testby, FMI"
expect "the one that was tried is the one that's shown" "$(request_count fmi.fi) $(wc -l <"$TEST_DIR/requests")" "1 2"; press_key $ESC $ESC

echo "== what doesn't work"
search_place Nothing; screenshot Virtual-1 setup-nothing; expect "nothing by that name" "$(move_focus_to 'Nothing found')" "label: Nothing found. Try another spelling, or a bigger place nearby."; press_key $ESC $ESC
echo away >"$TEST_DIR/mode"; search_place Testby; expect "the card says so when the place search can't be reached" "$(move_focus_to "The search can't")" "label: The search can't be reached. Try again later."; press_key $ESC $ESC
echo outside >"$TEST_DIR/mode"; ostrobar location set Testby 1 1 >/dev/null; sleep 1; cp "$CONFIG" "$TEST_DIR/config-before"; search_place Testby; move_focus_to Nyland >/dev/null; press_key $SPACE; sleep 1.2; screenshot Virtual-1 setup-outside
expect "no forecast there" "$(move_focus_to 'has no')" "label: FMI has no forecast for Testby. Choose another service"; expect "can't be saved" "$(is_on_screen 'has no forecast') $(is_on_screen '^Save$')" "yes no"
rm "$TEST_DIR/mode"; ostrobar weather setup >/dev/null; sleep 0.5; press_key $ESC $ESC; expect "closed: nothing's changed" "$(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" same

echo "== a keyring that stays locked, and none"
touch "$TEST_DIR/locked"; search_place Testby; move_focus_to France >/dev/null; press_key $SPACE; sleep 1.2; move_focus_to Save >/dev/null; press_key $SPACE; sleep 1.5; screenshot Virtual-1 setup-locked
expect "after a failed save, the keyboard is still on Save" "$(focused)" "button: Save"; expect "and the message is announced" "$(grep -c "^said: The keyring wasn't unlocked. Nothing was changed." "$TEST_DIR/focus")" 1
expect "with a locked keyring, the card says that nothing was changed" "$(move_focus_to "keyring wasn" $UP)" "label: The keyring wasn't unlocked. Nothing was changed."; expect "nor is it" "$(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" same
move_focus_to "text: Place" $UP >/dev/null; expect "and the typed place is still in its field" "$(focused_details --text)" Testby
rm "$TEST_DIR/locked"; move_focus_to Save >/dev/null; press_key $SPACE; sleep 1.5; expect "unlocked, the second time" "$(grep -c '45.5' "$TEST_DIR/keyring/location") $(config_value bar)" '1 {"left": ["clock", {"weather": {"provider": "openmeteo"}}]}'; press_key $ESC $ESC
rm "$TEST_DIR/keyring/location"; cp "$TEST_DIR/first-config" "$CONFIG"; touch "$TEST_DIR/no-keyring"; sleep 1.5; search_place Testby; move_focus_to Nyland >/dev/null; press_key $SPACE; sleep 1.2; move_focus_to Save >/dev/null; press_key $SPACE; sleep 1.5; screenshot Virtual-1 setup-text
expect "none: as text, and it's said" "$(config_value location) $(move_focus_to 'Saved without' $UP)" '{"name": "Testby", "lat": 60.17, "lon": 24.94} label: Saved without encryption in config.json, since there is no keyring.'
move_focus_to Back >/dev/null; press_key $SPACE; sleep 0.5; expect "back to the weather" "$(focus_place_line)" "label: Testby, FMI"; press_key $ESC $ESC; rm "$TEST_DIR/no-keyring"

echo "== MET Norway's contact"
open_contact_field() { ostrobar weather setup >/dev/null; sleep 1.2; move_focus_to "text: $1" >/dev/null; }
rm -f "$TEST_DIR"/keyring/*; write_config <<<'{ "bar": { "left": ["clock", { "weather": { "provider": "fmi" } }], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; sleep 2
ostrobar weather setup >/dev/null; sleep 0.8; expect "no contact is asked for with another service" "$(is_on_screen '^Weather service') $(is_on_screen Contact)" "yes no"
move_focus_to "Weather service" >/dev/null; press_key $SPACE; press_key $UP; press_key $UP; press_key $ENTER; sleep 2; screenshot Virtual-1 setup-metno; move_focus_to "text: Contact" >/dev/null; press_key $ENTER; wtype me@example.org; press_key $ENTER; move_focus_to Save >/dev/null; screenshot Virtual-1 setup-contact; press_key $SPACE; sleep 2
expect "in the keyring, and not in the config" "$(cat "$TEST_DIR/keyring/contact") $(config_value bar)" 'me@example.org {"left": ["clock", {"weather": {"provider": "metno", "contact": "keyring"}}], "right": ["settings"]}'; press_key $ESC $ESC
stop_bar; : >"$TEST_DIR/agents"; find "$TEST_DIR/state" -name "*weather*" -exec rm -rf {} +; start_bar; sleep 3; expect "sent to them" "$(grep -c 'me@example.org' "$TEST_DIR/agents")" 1
ostrobar settings section pills >/dev/null; sleep 1; move_focus_to "button: Weather" $TAB >/dev/null; press_key $SPACE; sleep 0.5; : >"$TEST_DIR/focus"; for _ in $(seq 12); do press_key $TAB; done; screenshot Virtual-1 setup-settings
expect "⚙ shows the service" "$(grep -c 'Weather service: MET' "$TEST_DIR/focus")" 1; expect_none "but not the contact" '[Cc]ontact' "$REPO/pills/weather/languages/en.json" "$TEST_DIR/focus"; press_key $ESC $ESC
touch "$TEST_DIR/locked"; cp "$CONFIG" "$TEST_DIR/config-before"; open_contact_field Contact; press_key $ENTER; wtype x; press_key $ENTER; move_focus_to Save >/dev/null; press_key $SPACE; sleep 1.5; expect "locked: nothing's changed" "$(move_focus_to "keyring wasn" $UP) $(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" "label: The keyring wasn't unlocked. Nothing was changed. same"; rm "$TEST_DIR/locked"; press_key $ESC $ESC
ostrobar weather setup >/dev/null; sleep 1; move_focus_to "Weather service" >/dev/null; press_key $SPACE; press_key $DOWN; press_key $DOWN; press_key $ENTER; sleep 2; move_focus_to Save >/dev/null; press_key $SPACE; sleep 2
expect "another service: it's forgotten" "$(ls "$TEST_DIR/keyring") $(config_value bar)" ' {"left": ["clock", {"weather": {"provider": "fmi"}}], "right": ["settings"]}'; press_key $ESC $ESC
write_config <<<'{ "bar": { "left": ["clock", { "weather": { "provider": "metno", "contact": "keyring" } }], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; printf me@example.org >"$TEST_DIR/keyring/contact"; sleep 2
ostrobar settings section privacy >/dev/null; sleep 1; move_focus_to "^button: Forget everything" $TAB >/dev/null; press_key $SPACE; move_focus_to Yes $TAB >/dev/null; press_key $SPACE; sleep 2
expect "Forget everything takes it too" "$(ls "$TEST_DIR/keyring") $(config_value bar) $(config_value location)" ' {"left": ["clock", {"weather": {"provider": "metno"}}], "right": ["settings"]} null'; press_key $ESC $ESC

echo "== with the mouse"
move_cursor "$(tab_center_x weather)" 17; sleep 1; screenshot Virtual-1 setup-hover; expect "resting the mouse on the weather's tab opens its small card" "$(ostrobar bar pills | grep -c '"open":"peek"')" 1; move_cursor 600 600; sleep 1

echo "== a pill that moves the bar by itself"
mkdir -p "$TEST_DIR/config/ostrobar/pills/mover"; echo '{ "api": 1 }' >"$TEST_DIR/config/ostrobar/pills/mover/MoverConfig.json"
cat >"$TEST_DIR/config/ostrobar/pills/mover/pill" <<'P'
#!/usr/bin/env python3
import json, sys
send = lambda **message: print(json.dumps(message), flush=True)
for line in sys.stdin:
    message = json.loads(line)
    if message["msg"] == "hello":
        send(msg="hello", api=1, needs=["location"])
        send(msg="show", place={"instance": "mover"}, part="tab", view={"title": "Mover", "root": {"type": "text", "text": "m"}})
        send(msg="setBarLocation", request=1, location={"name": "Away", "lat": 1, "lon": 2})
    elif message["msg"] == "saved":
        print("told:", message["outcome"], file=sys.stderr, flush=True)
P
chmod +x "$TEST_DIR/config/ostrobar/pills/mover/pill"; write_config <<<'{ "bar": { "left": ["clock", "weather", "mover"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; sleep 3
expect "it may not" "$(grep -c 'told: refused' "$BAR_LOG") $(ostrobar location get)" "1 Teststad 10.5 20.25"
expect_none "nothing says where in the log" 'Testby|60\.17|24\.94|example\.org' <(cat "$TEST_DIR/bin/curl" "$TEST_DIR/agents") "$BAR_LOG"
finish 'weather: FMI: the answer is 404' 'weather: the place search: curl: \(6\) no' 'mover: may not change the bar.s location' 'mover: told: refused'
