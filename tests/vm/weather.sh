# bash tests/vm/weather.sh: the weather pill: what it asks for and when, the place from the keyring, the card with the
# keyboard, and what's said when something's wrong. The service and the keyring are stand-ins: nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
mkdir "$TEST_DIR/bin" "$TEST_DIR/keyring"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/keyring-requests"; : >"$TEST_DIR/curl-arguments"; echo ok >"$TEST_DIR/mode"; echo 12 >"$TEST_DIR/first-temperature"
# A stand-in for curl. Each request is written to $TEST_DIR/requests. $TEST_DIR/mode is ok, away, outside, many or slow
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
echo "\$*" >>"$TEST_DIR/curl-arguments"; cat >"$TEST_DIR/config.\$\$"; mode=\$(cat "$TEST_DIR/mode"); warm=\$(cat "$TEST_DIR/first-temperature")
grep -E '^(url|user-agent)' "$TEST_DIR/config.\$\$" >>"$TEST_DIR/requests"; rm "$TEST_DIR/config.\$\$"
case \$mode in
    away) echo "curl: (6) Could not resolve host" >&2; exit 6 ;;
    outside) printf 'FIELD POINT OUT OF BOUNDS\n404'; exit ;;
    many) printf 'slow down\n429'; exit ;;
    slow) sleep 3 ;;
esac
python3 - "\$warm" <<'P'
import json, sys, time
warm, start = float(sys.argv[1]), int(time.time() // 3600) * 3600
def forecast_step(hours):
    time_text = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(start + hours * 3600))
    rain = 1.2 if hours in (2, 3) else 0
    return {"time": time_text, "data": {"air_temperature": warm + hours % 24 / 4, "wind_speed": 4.4, "wind_from_direction": 200, "wind_speed_of_gust": 9.1,
            "precipitation_amount_mean": rain, "probability_of_precipitation": 70 if rain else 5, "relative_humidity": 81, "symbol_code": 19 if rain else 1 + hours % 6}}
print(json.dumps({"timeSeries": [forecast_step(hours) for hours in range(8 * 24)]}), end="\n200")
P
C
# A stand-in for `secret-tool lookup service S account A`, which reads $TEST_DIR/keyring/A once $TEST_DIR/locked is gone
cat >"$TEST_DIR/bin/secret-tool" <<K
#!/bin/sh
echo "\$*" >>"$TEST_DIR/keyring-requests"
while [ -e "$TEST_DIR/locked" ]; do sleep 0.1; done
cat "$TEST_DIR/keyring/\$5" 2>/dev/null
K
cat >"$TEST_DIR/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Collection*) [ -e "$TEST_DIR/locked" ] && echo "b true" || echo "b false" ;; *SearchItems*) for account; do :; done; [ -e "$TEST_DIR/keyring/\$account" ] && echo 'aoao 0 1 "/org/7"' || echo 'aoao 0 0' ;; *) exec /usr/bin/busctl "\$@" ;; esac
B
# A stand-in for systemd-run, which the pill uses to open a page in the browser
printf '#!/bin/sh\ncase "$*" in *xdg-open*) echo "$*" >>"%s/opened" ;; *) exec /usr/bin/systemd-run "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/systemd-run"
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
request_count() { grep -c '^url' "$TEST_DIR/requests"; }
requested_place() { grep '^url' "$TEST_DIR/requests" | tail -1 | grep -oE 'lon/[^/]*/lat/[^/]*|lat=[^&]*&lon=[^&"]*|latitude=[^&]*&longitude=[^&]*'; }
wait_for_requests() { attempts=0; until [ "$(request_count)" -ge "$1" ] || [ $((attempts += 1)) -gt 50 ]; do sleep 0.1; done; sleep 0.8; }
configure_weather() { write_config <<<"{ \"language\": \"sv\", \"bar\": { \"left\": [\"clock\", ${2:-\"weather\"}] }, $1 }"; sleep 1.8; }
start_bar_and_record_focus() { start_bar; move_cursor 600 600; sleep 0.5; record_focus; }
LOCATION_SETTING='"location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }'

echo "== a place written in the config"
write_config <<<"{ \"language\": \"sv\", \"bar\": { \"left\": [\"clock\", \"weather\"] }, $LOCATION_SETTING }"; start_bar_and_record_focus; wait_for_requests 1
expect "the weather is fetched only once at the start" "$(request_count)" 1; expect "for that place" "$(requested_place)" "lon/20.2500/lat/10.5000"
expect "it says who asks" "$(grep -c 'user-agent = "ostrobar-weather/[0-9.]* (+https://' "$TEST_DIR/requests")" 1
expect_none "and where isn't on its command line" '20\.25|10\.5' "$CONFIG" "$TEST_DIR/curl-arguments"
expect "the keyring's left alone" "$(wc -l <"$TEST_DIR/keyring-requests")" 0
tab_text weather; expect "the tab, in words" "$(tab_text weather | grep -cE '^button: Väder: .*, 1[0-9]°$')" 1
screenshot Virtual-1 weather-tab
ostrobar weather refresh; sleep 0.6; expect "one that's new isn't asked for again" "$(request_count)" 1

echo "== the card, with the keyboard"
ostrobar bar focusPill weather >/dev/null; sleep 0.6; press_key $ENTER; sleep 0.5; screenshot Virtual-1 weather-card
for i in $(seq 12); do echo "     $(focused)"; press_key $DOWN; done >"$TEST_DIR/walk"; cat "$TEST_DIR/walk"
expect "the card says the place and the service" "$(grep -c 'label: Teststad, SMHI' "$TEST_DIR/walk")" 1
expect "now, as one" "$(grep -cE 'label: 1[0-9]°, .*, känns som' "$TEST_DIR/walk")" 1
expect "an hour, as one" "$(grep -cE 'label: [0-9][0-9]:[0-9][0-9], 1[0-9]°' "$TEST_DIR/walk")" 1
expect "a decimal comma" "$(grep -cE "[0-9],[0-9] millimeter" "$TEST_DIR/walk" | sed "s/^[1-9].*/some/")" some; expect_none "and no decimal point" '[0-9]\.[0-9]' "$TEST_DIR/bin/curl" "$TEST_DIR/walk"
expect "the card has a line for today" "$(grep -c 'label: Idag: ' "$TEST_DIR/walk")" 1; expect "the card has a line for tomorrow" "$(grep -c 'label: Imorgon: ' "$TEST_DIR/walk")" 1
attempts=0; until focused | grep -qE 'label: [0-9][0-9]:' || [ $((attempts += 1)) -gt 14 ]; do press_key $UP; done; first_hour=$(focused); screenshot Virtual-1 weather-hour; press_key $RIGHT; second_hour=$(focused)
expect "→ along the hours" "$([ "$first_hour" != "$second_hour" ] && echo "$second_hour" | grep -cE 'label: [0-9][0-9]:')" 1; press_key $LEFT; expect "← goes back to the hour before" "$(focused)" "$first_hour"
move_focus_to "Väderdata" $TAB >/dev/null; expect "the last line says where the forecast is from" "$(focused | grep -c 'Väderdata från SMHI')" 1; screenshot Virtual-1 weather-credit
press_key $SPACE; sleep 0.3; expect "and opens the service's page" "$(grep -c 'xdg-open https://www.smhi.se/' "$TEST_DIR/opened")" 1
press_key $ESC $ESC; move_cursor 600 600; sleep 0.5

echo "== moved"
echo slow >"$TEST_DIR/mode"; echo 30 >"$TEST_DIR/first-temperature"
first_place_file_count() { grep -rlE '105000|202500|10\.5|20\.25' "$TEST_DIR/state/ostrobar/pills/weather" | wc -l; }; expect "the weather of the first place is kept" "$(first_place_file_count | sed 's/^[1-9].*/yes/')" yes
configure_weather '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }'; expect "the old place's isn't shown" "$(tab_text weather)" "button: Väder: Hämtar…"
wait_for_requests 2; sleep 3; echo ok >"$TEST_DIR/mode"; expect "the new one's is" "$(tab_text weather | grep -cE '3[0-9]°$')" 1; expect "the weather is fetched for the new place" "$(requested_place)" "lon/50.5000/lat/40.5000"
expect "and the old place isn't kept" "$(first_place_file_count)" 0

echo "== another service, and units"
requests_before=$(request_count); configure_weather '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }, "units": { "temperature": "fahrenheit" }'
expect "Fahrenheit, without asking again" "$(tab_text weather | grep -cE ' (8[6-9]|9[0-9])°$') $(($(request_count) - requests_before))" "1 0"
configure_weather '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }' '{ "weather": { "provider": "openmeteo", "model": "icon_seamless" } }'; wait_for_requests $((requests_before + 1))
expect "the other one's asked" "$(grep '^url' "$TEST_DIR/requests" | tail -1 | grep -c 'open-meteo.com.*models=icon_seamless')" 1

echo "== a bar that's started again"
configure_weather '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }'; wait_for_requests $((requests_before + 2)); stop_bar; requests_before=$(request_count); start_bar_and_record_focus
expect "shows what it had" "$(tab_text weather | grep -cE '3[0-9]°$')" 1; expect "and doesn't ask for what's new" "$(($(request_count) - requests_before))" 0

touch "$REPO/target/release/ostrobar-weather"; sleep 3; expect "a new program of it is told the place too" "$(tab_text weather | grep -cE '3[0-9]°$')" 1

echo "== trouble"
for trouble in "away SMHI går inte att nå" "outside SMHI har ingen prognos för" "many SMHI går inte att nå"; do
    echo "${trouble%% *}" >"$TEST_DIR/mode"; stop_bar; rm -rf "$TEST_DIR/state/ostrobar/pills/weather"; requests_before=$(request_count); start_bar_and_record_focus; wait_for_requests $((requests_before + 1))
    expect "the tab says what's wrong with the service (${trouble%% *})" "$(tab_text weather | grep -c "${trouble#* }")" 1
done
screenshot Virtual-1 weather-trouble; expect "a service that says no is asked once" "$(($(request_count) - requests_before))" 1; echo ok >"$TEST_DIR/mode"

echo "== the place in the keyring"
stop_bar; echo '{"name": "Hemma", "lat": 59.33456, "lon": -28.06321}' >"$TEST_DIR/keyring/home"; : >"$TEST_DIR/keyring-requests"; touch "$TEST_DIR/locked"; requests_before=$(request_count)
write_config <<<'{ "language": "sv", "bar": { "left": ["clock", "weather"] }, "location": "home", "home": "keyring" }'; start_bar_and_record_focus
expect "nothing's asked for while it's locked" "$(($(request_count) - requests_before))" 0; expect "the tab says that it's loading while the keyring is locked" "$(tab_text weather)" "button: Väder: Hämtar…"
rm "$TEST_DIR/locked"; wait_for_requests $((requests_before + 1)); expect "then it's home" "$(requested_place)" "lon/-28.0632/lat/59.3346"
expect "the place is read from the keyring only once" "$(wc -l <"$TEST_DIR/keyring-requests")" 1
requests_before=$(request_count); configure_weather '"location": "home", "home": "keyring", "roundHome": true'; wait_for_requests $((requests_before + 1))
expect "rounded, when that's wanted" "$(requested_place | grep -c '28\.0632\|59\.3346')" 0; expect "by a little" "$(requested_place | grep -cE -- '-28\.06[0-9]*/lat/59\.33')" 1; expect "and still read once" "$(wc -l <"$TEST_DIR/keyring-requests")" 1
expect_none "nothing says where in the log" '59\.33|28\.06|Hemma' "$TEST_DIR/keyring/home" "$BAR_LOG"
stop_bar; rm "$TEST_DIR/keyring/home"; rm -rf "$TEST_DIR/state/ostrobar/pills/weather"; requests_before=$(request_count); start_bar_and_record_focus
expect "one that can't be read" "$(tab_text weather | grep -c 'Din plats går inte att läsa')" 1; expect "isn't asked about" "$(($(request_count) - requests_before))" 0
echo '{"name": "Hemma", "lat": 59.33456, "lon": -28.06321}' >"$TEST_DIR/keyring/home"; ostrobar bar focusPill weather >/dev/null; sleep 0.5; press_key $ENTER; wait_for_requests $((requests_before + 1)); press_key $ESC $ESC
expect "opened again, it's found" "$(($(request_count) - requests_before)) $(tab_text weather | grep -cE '3[0-9]°$')" "1 1"

echo "== nobody who hasn't asked is told"
expect "only the weather" "$(grep -o '[a-zA-Z]*: is told where the bar is' "$BAR_LOG" | sort -u)" "weather: is told where the bar is"
# The stand-in answers Open-Meteo with a forecast from SMHI: the test only looks at what is asked.
finish 'weather: Open-Meteo: the answer isn.t a forecast' 'the place isn.t in the keyring' 'weather: SMHI: '
