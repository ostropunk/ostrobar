# bash tests/vm/weather.sh: the weather pill: what it asks for and when, the place from the keyring, the card with the
# keyboard, and what's said when something's wrong. The service and the keyring are stand-ins: nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir "$T/bin" "$T/keyring"; : >"$T/asked"; : >"$T/looked"; : >"$T/line"; echo ok >"$T/mode"; echo 12 >"$T/warm"
# curl: what it was asked goes to $T/asked; $T/mode: ok, away, outside, many, slow
cat >"$T/bin/curl" <<C
#!/bin/sh
echo "\$*" >>"$T/line"; cat >"$T/config.\$\$"; mode=\$(cat "$T/mode"); warm=\$(cat "$T/warm")
grep -E '^(url|user-agent)' "$T/config.\$\$" >>"$T/asked"; rm "$T/config.\$\$"
case \$mode in
    away) echo "curl: (6) Could not resolve host" >&2; exit 6 ;;
    outside) printf 'FIELD POINT OUT OF BOUNDS\n404'; exit ;;
    many) printf 'slow down\n429'; exit ;;
    slow) sleep 3 ;;
esac
python3 - "\$warm" <<'P'
import json, sys, time
warm, start = float(sys.argv[1]), int(time.time() // 3600) * 3600
def step(i):
    at = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(start + i * 3600))
    rain = 1.2 if i in (2, 3) else 0
    return {"time": at, "data": {"air_temperature": warm + i % 24 / 4, "wind_speed": 4.4, "wind_from_direction": 200, "wind_speed_of_gust": 9.1,
            "precipitation_amount_mean": rain, "probability_of_precipitation": 70 if rain else 5, "relative_humidity": 81, "symbol_code": 19 if rain else 1 + i % 6}}
print(json.dumps({"timeSeries": [step(i) for i in range(8 * 24)]}), end="\n200")
P
C
# secret-tool lookup service S account A: $T/keyring/A, once $T/locked is gone
cat >"$T/bin/secret-tool" <<K
#!/bin/sh
echo "\$*" >>"$T/looked"
while [ -e "$T/locked" ]; do sleep 0.1; done
cat "$T/keyring/\$5" 2>/dev/null
K
cat >"$T/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Collection*) [ -e "$T/locked" ] && echo "b true" || echo "b false" ;; *) exec /usr/bin/busctl "\$@" ;; esac
B
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
asked() { grep -c '^url' "$T/asked"; }
where() { grep '^url' "$T/asked" | tail -1 | grep -oE 'lon/[^/]*/lat/[^/]*|lat=[^&]*&lon=[^&"]*|latitude=[^&]*&longitude=[^&]*'; }
tab() { o bar navTo weather >/dev/null; sleep 0.6; on; key $ESC; }
until_asked() { n=0; until [ "$(asked)" -ge "$1" ] || [ $((n += 1)) -gt 50 ]; do sleep 0.1; done; sleep 0.8; }
with() { config <<<"{ \"language\": \"sv\", \"bar\": { \"left\": [\"clock\", ${2:-\"weather\"}] }, $1 }"; sleep 1.8; }
TAB=15 ENTER=28 UP=103 DOWN=108 LEFT=105 RIGHT=106 ESC=1
start() { begin; point 600 600; sleep 0.5; kill $LISTENS 2>/dev/null; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5; }
HERE='"location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }'

echo "== a place written in the config"
config <<<"{ \"language\": \"sv\", \"bar\": { \"left\": [\"clock\", \"weather\"] }, $HERE }"; start; until_asked 1
ok "asked once" "$(asked)" 1; ok "for that place" "$(where)" "lon/20.2500/lat/10.5000"
ok "it says who asks" "$(grep -c 'user-agent = "ostrobar-weather (+https://' "$T/asked")" 1
ok "and where isn't on its command line" "$(grep -c '20\.25' "$T/line")" 0
ok "the keyring's left alone" "$(wc -l <"$T/looked")" 0
tab; ok "the tab, in words" "$(tab | grep -cE '^button: Väder: .*, 1[0-9]°$')" 1
shot Virtual-1 weather-tab
o weather refresh; sleep 0.6; ok "one that's new isn't asked for again" "$(asked)" 1

echo "== the card, with the keyboard"
o bar navTo weather >/dev/null; sleep 0.6; key $ENTER; sleep 0.5; shot Virtual-1 weather-card
for i in $(seq 12); do echo "     $(on)"; key $DOWN; done >"$T/walk"; cat "$T/walk"
ok "the place" "$(grep -c 'label: Teststad, SMHI' "$T/walk")" 1
ok "now, as one" "$(grep -cE 'label: 1[0-9]°, .*, känns som' "$T/walk")" 1
ok "an hour, as one" "$(grep -cE 'label: [0-9][0-9]:[0-9][0-9], 1[0-9]°' "$T/walk")" 1
ok "a decimal comma" "$(grep -cE "[0-9],[0-9] millimeter" "$T/walk" | sed "s/[1-9]/some/") $(grep -cE "[0-9]\.[0-9]" "$T/walk")" "some 0"
ok "today" "$(grep -c 'label: Idag: ' "$T/walk")" 1; ok "tomorrow" "$(grep -c 'label: Imorgon: ' "$T/walk")" 1
n=0; until on | grep -qE 'label: [0-9][0-9]:' || [ $((n += 1)) -gt 14 ]; do key $UP; done; first=$(on); shot Virtual-1 weather-hour; key $RIGHT; second=$(on)
ok "→ along the hours" "$([ "$first" != "$second" ] && echo "$second" | grep -cE 'label: [0-9][0-9]:')" 1; key $LEFT; ok "← back" "$(on)" "$first"
key $ESC $ESC; point 600 600; sleep 0.5

echo "== moved"
echo slow >"$T/mode"; echo 30 >"$T/warm"
with '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }'; ok "the old place's isn't shown" "$(tab)" "button: Väder: Hämtar…"
until_asked 2; sleep 3; echo ok >"$T/mode"; ok "the new one's is" "$(tab | grep -cE '3[0-9]°$')" 1; ok "from there" "$(where)" "lon/50.5000/lat/40.5000"
ok "and the old place isn't kept" "$(grep -rlE '105000|202500|10\.5|20\.25' "$T/state/ostrobar-rs/pills/weather" | wc -l)" 0

echo "== another service, and units"
before=$(asked); with '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }, "units": { "temperature": "fahrenheit" }'
ok "Fahrenheit, without asking again" "$(tab | grep -cE ' (8[6-9]|9[0-9])°$') $(($(asked) - before))" "1 0"
with '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }' '{ "weather": { "provider": "openmeteo", "model": "icon_seamless" } }'; until_asked $((before + 1))
ok "the other one's asked" "$(grep '^url' "$T/asked" | tail -1 | grep -c 'open-meteo.com.*models=icon_seamless')" 1

echo "== a bar that's started again"
with '"location": { "name": "Annanstad", "lat": 40.5, "lon": 50.5 }'; until_asked $((before + 2)); end; before=$(asked); start
ok "shows what it had" "$(tab | grep -cE '3[0-9]°$')" 1; ok "and doesn't ask for what's new" "$(($(asked) - before))" 0

touch "$REPO/target/release/ostrobar-weather"; sleep 3; ok "a new program of it is told the place too" "$(tab | grep -cE '3[0-9]°$')" 1

echo "== trouble"
for what in "away SMHI går inte att nå" "outside SMHI har ingen prognos för" "many SMHI går inte att nå"; do
    echo "${what%% *}" >"$T/mode"; end; rm -rf "$T/state/ostrobar-rs/pills/weather"; before=$(asked); start; until_asked $((before + 1))
    ok "${what%% *}" "$(tab | grep -c "${what#* }")" 1
done
shot Virtual-1 weather-trouble; ok "a service that says no is asked once" "$(($(asked) - before))" 1; echo ok >"$T/mode"

echo "== the place in the keyring"
end; echo '{"name": "Hemma", "lat": 59.33456, "lon": 18.06321}' >"$T/keyring/home"; : >"$T/looked"; touch "$T/locked"; before=$(asked)
config <<<'{ "language": "sv", "bar": { "left": ["clock", "weather"] }, "location": "home", "home": "keyring" }'; start
ok "nothing's asked for while it's locked" "$(($(asked) - before))" 0; ok "nor shown" "$(tab)" "button: Väder: Hämtar…"
rm "$T/locked"; until_asked $((before + 1)); ok "then it's home" "$(where)" "lon/18.0632/lat/59.3346"
ok "read once" "$(wc -l <"$T/looked")" 1
before=$(asked); with '"location": "home", "home": "keyring", "roundHome": true'; until_asked $((before + 1))
ok "rounded, when that's wanted" "$(where | grep -c '18\.0632\|59\.3346')" 0; ok "by a little" "$(where | grep -cE '18\.06[0-9]*/lat/59\.33')" 1; ok "and still read once" "$(wc -l <"$T/looked")" 1
ok "nothing says where in the log" "$(grep -cE '59\.33|18\.06|Hemma' "$LOG")" 0
end; rm "$T/keyring/home"; rm -rf "$T/state/ostrobar-rs/pills/weather"; before=$(asked); start
ok "one that can't be read" "$(tab | grep -c 'Din plats går inte att läsa')" 1; ok "isn't asked about" "$(($(asked) - before))" 0
echo '{"name": "Hemma", "lat": 59.33456, "lon": 18.06321}' >"$T/keyring/home"; o bar navTo weather >/dev/null; sleep 0.5; key $ENTER; until_asked $((before + 1)); key $ESC $ESC
ok "opened again, it's found" "$(($(asked) - before)) $(tab | grep -cE '3[0-9]°$')" "1 1"

echo "== nobody who hasn't asked is told"
ok "only the weather" "$(grep -o '[a-zA-Z]*: is told where the bar is' "$LOG" | sort -u)" "weather: is told where the bar is"
grep -iE 'warn|error|panick' "$LOG" | grep -v 'in the keyring' | sort | uniq -c | head
echo "$BAD failed"
