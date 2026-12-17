# bash tests/vm/setup.sh: another place and service, chosen in the weather's card with the keyboard and the mouse; what's written then, and when
# nothing is. The services, the place search and the keyring are stand-ins: nothing here touches a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir "$T/bin" "$T/keyring"; : >"$T/asked"
# curl: $T/mode: ok, away (the search), outside (FMI)
cat >"$T/bin/curl" <<C
#!/bin/sh
asks=\$(cat); url=\$(echo "\$asks" | grep '^url'); echo "\$asks" | grep '^user-agent' >>"$T/agents"; echo "\$url" >>"$T/asked"; mode=\$(cat "$T/mode" 2>/dev/null)
case "\$mode \$url" in
    away*geocoding*) echo "curl: (6) no" >&2; exit 6 ;;
    *geocoding*name=Nothing*) printf '{"generationtime_ms": 0.3}\n200'; exit ;;
    *geocoding*) printf '{"results": [{"name": "Testby", "latitude": 60.17, "longitude": 24.94, "country_code": "FI", "country": "Finland", "admin1": "Nyland"}, {"name": "Testby", "latitude": 45.5, "longitude": 4.5, "country_code": "FR", "country": "France", "admin1": "Rhône"}]}\n200'; exit ;;
    outside*fmi*) printf 'OUT OF BOUNDS\n404'; exit ;;
esac
python3 - "\$url" <<'P'
import sys, time
start = int(time.time() // 3600) * 3600
at = [start + i * 3600 for i in range(48)]
iso = lambda t: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))
if "fmi" in sys.argv[1]:
    one = lambda t, name, value: f"<wfs:member><BsWfs:BsWfsElement><BsWfs:Time>{iso(t)}</BsWfs:Time><BsWfs:ParameterName>{name}</BsWfs:ParameterName><BsWfs:ParameterValue>{value}</BsWfs:ParameterValue></BsWfs:BsWfsElement></wfs:member>"
    print("".join(one(t, n, v) for t in at for n, v in [("Temperature", 7), ("WindSpeedMS", 2), ("WeatherSymbol3", 1)]), end="\n200")
elif "open-meteo" in sys.argv[1]:
    import json
    names = "temperature_2m relative_humidity_2m precipitation precipitation_probability weather_code wind_speed_10m wind_direction_10m wind_gusts_10m".split()
    print(json.dumps({"hourly": {"time": at, **{n: [21 if n == "temperature_2m" else 0] * 48 for n in names}}}), end="\n200")
elif "met.no" in sys.argv[1]:
    import json
    now = {"instant": {"details": {"air_temperature": 3, "wind_speed": 1}}, "next_1_hours": {"summary": {"symbol_code": "clearsky_day"}, "details": {"precipitation_amount": 0}}}
    print(json.dumps({"properties": {"timeseries": [{"time": iso(t), "data": now} for t in at]}}), end="\n200")
else:
    import json
    print(json.dumps({"timeSeries": [{"time": iso(t), "data": {"air_temperature": -3, "wind_speed": 1, "symbol_code": 1}} for t in at]}), end="\n200")
P
C
cat >"$T/bin/secret-tool" <<K
#!/bin/sh
do=\$1; for account; do :; done
case \$do in
    lookup) [ -e "$T/locked" ] && exit 1; cat "$T/keyring/\$account" 2>/dev/null ;;
    store) [ -e "$T/locked" ] && exit 1; sleep 0.3; cat >"$T/keyring/\$account" ;;
    clear) rm -f "$T/keyring/\$account" ;;
esac
K
cat >"$T/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Collection*) [ -e "$T/locked" ] && echo "b true" || echo "b false"; exit ;; *SearchItems*) ;; *) exec /usr/bin/busctl "\$@" ;; esac
[ -e "$T/none" ] && exit 1
for account; do :; done
if [ -e "$T/keyring/\$account" ]; then echo 'aoao 0 1 "/org/7"'; else echo 'aoao 0 0'; fi
B
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
says() { python3 - "$CONFIG" "$1" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2])))
P
}
to() { n=0; until on | grep -q "$1" || [ $((n += 1)) -gt 14 ]; do key ${2:-$DOWN}; done; on; }
# (up to the line with the place, and to its start)
top() { to 'Change place\|Testby, FMI' $UP >/dev/null; on | grep -q Change && key $LEFT; on; }
asked() { grep -c "$1" "$T/asked"; }
search() { o weather setup >/dev/null; sleep 0.8; wtype "$1"; key $ENTER; sleep 1; }
TAB=15 ENTER=28 SPACE=57 UP=103 DOWN=108 LEFT=105 RIGHT=106 ESC=1
cat >"$T/first" <<'C'
// mine
{
    "bar": { "left": ["clock", { "weather": { "provider": "openmeteo", "model": "icon_seamless" } }] },   // two
    "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 }
}
C
cp "$T/first" "$CONFIG"; begin; point 600 600; sleep 0.5; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 3

echo "== with the keyboard"
o bar navTo weather >/dev/null; sleep 0.5; key $ENTER; shot Virtual-1 setup-card; to "label: Teststad" $UP >/dev/null; key $RIGHT $LEFT; sleep 1; shot Virtual-1 setup-place; ok "the ring's around the text" "$(python3 "$(dirname "$0")/ring.py" "$SHOTS/setup-place.png" 440 455)" level; key $RIGHT; ok "the marker says what it is" "$(on)" "button: Change place or service"
key $SPACE; sleep 0.5; shot Virtual-1 setup-start; ok "the keyboard's in the field" "$(on)" "text: Place"; : >"$T/asked"
wtype "Test & by"; ok "nothing's sent as it's typed" "$(wc -l <"$T/asked")" 0; key $ENTER; sleep 1; shot Virtual-1 setup-found
ok "it's sent as it is" "$(asked 'name=Test%20%26%20by&count=8&language=en')" 1
ok "two by that name, told apart" "$(to Nyland)" "button: Testby, Nyland, Finland"; key $SPACE; sleep 1.2; shot Virtual-1 setup-picked
ok "the keyboard's on it" "$(on)" "label: Testby, Nyland, Finland"; ok "the country's service is suggested" "$(to 'Weather service' | grep -c 'Weather service: FMI (made for that country)')" 1; ok "and tried, there" "$(asked 'fmi.fi.*latlon=60.1700,24.9400')" 1
ok "it works" "$(to 'Forecast found')" "label: Forecast found: 7°, Clear sky now."; ok "nothing's written yet" "$(cmp "$CONFIG" "$T/first" && echo same)$(ls "$T/keyring")" same
to Save >/dev/null; ok "save" "$(on)" "button: Save"; key $SPACE; sleep 1.5; shot Virtual-1 setup-saved
ok "the place is in the keyring" "$(says location) $(cat "$T/keyring/location")" '"keyring" {"name":"Testby","lat":60.17,"lon":24.94}'
ok "the service in the config, without the other's model" "$(says bar)" '{"left": ["clock", {"weather": {"provider": "fmi"}}]}'; ok "the comments are there" "$(grep -c '// mine\|// two' "$CONFIG")" 2
ok "the card's open, with the weather there" "$(o bar pills | grep -c '"open":"full"') $(top)" "1 label: Testby, FMI"
ok "the one that was tried is the one that's shown" "$(asked fmi.fi) $(wc -l <"$T/asked")" "1 2"; key $ESC $ESC

echo "== what doesn't work"
search Nothing; shot Virtual-1 setup-nothing; ok "nothing by that name" "$(to 'Nothing by')" "label: Nothing by that name; another spelling, or a bigger place nearby?"; key $ESC $ESC
echo away >"$T/mode"; search Testby; ok "no search" "$(to "Can't reach")" "label: Can't reach the place search. Try again later."; key $ESC $ESC
echo outside >"$T/mode"; o location set Testby 1 1 >/dev/null; sleep 1; cp "$CONFIG" "$T/was"; search Testby; to Nyland >/dev/null; key $SPACE; sleep 1.2; shot Virtual-1 setup-outside
ok "no forecast there" "$(to 'has no')" "label: FMI has no forecast for Testby: choose another service"; ok "can't be saved" "$(for _ in 1 2 3 4 5; do key $DOWN; on; done | grep -c Save)" 0
rm "$T/mode"; o weather setup >/dev/null; sleep 0.5; key $ESC $ESC; ok "closed: nothing's changed" "$(cmp "$CONFIG" "$T/was" && echo same)" same

echo "== a keyring that stays locked, and none"
touch "$T/locked"; search Testby; to France >/dev/null; key $SPACE; sleep 1.2; to Save >/dev/null; key $SPACE; sleep 1.5; shot Virtual-1 setup-locked
ok "locked" "$(to "keyring wasn")" "label: The keyring wasn't unlocked: nothing is changed."; ok "nor is it" "$(cmp "$CONFIG" "$T/was" && echo same)" same
rm "$T/locked"; to Save >/dev/null; key $SPACE; sleep 1.5; ok "unlocked, the second time" "$(grep -c '45.5' "$T/keyring/location") $(says bar)" '1 {"left": ["clock", {"weather": {"provider": "openmeteo"}}]}'; key $ESC $ESC
rm "$T/keyring/location"; cp "$T/first" "$CONFIG"; touch "$T/none"; sleep 1.5; search Testby; to Nyland >/dev/null; key $SPACE; sleep 1.2; to Save >/dev/null; key $SPACE; sleep 1.5; shot Virtual-1 setup-text
ok "none: as text, and it's said" "$(says location) $(to 'Saved as' $UP)" '{"name": "Testby", "lat": 60.17, "lon": 24.94} label: Saved as text in config.json: there'"'"'s no keyring.'
to Back >/dev/null; key $SPACE; sleep 0.5; ok "back to the weather" "$(top)" "label: Testby, FMI"; key $ESC $ESC; rm "$T/none"

echo "== MET Norway's contact"
contact() { o weather setup >/dev/null; sleep 1.2; to "text: $1" >/dev/null; }
rm -f "$T"/keyring/*; config <<<'{ "bar": { "left": ["clock", { "weather": { "provider": "fmi" } }], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; sleep 2
o weather setup >/dev/null; sleep 0.8; ok "not for another service" "$(for _ in 1 2 3 4; do key $DOWN; on; done | grep -c Contact)" 0
to "Weather service" $UP >/dev/null; key $SPACE; key $UP; key $UP; key $ENTER; sleep 2; shot Virtual-1 setup-metno; to "text: Contact" >/dev/null; key $ENTER; wtype me@example.org; key $ENTER; to Save >/dev/null; shot Virtual-1 setup-contact; key $SPACE; sleep 2
ok "in the keyring, and not in the config" "$(cat "$T/keyring/contact") $(says bar)" 'me@example.org {"left": ["clock", {"weather": {"provider": "metno", "contact": "keyring"}}], "right": ["settings"]}'; key $ESC $ESC
end; : >"$T/agents"; find "$T/state" -name "*weather*" -exec rm -rf {} +; begin; sleep 3; ok "sent to them" "$(grep -c 'me@example.org' "$T/agents")" 1
o settings section pills >/dev/null; sleep 1; to "button: Weather" $TAB >/dev/null; key $SPACE; sleep 0.5; : >"$T/focus"; for _ in $(seq 12); do key $TAB; done; shot Virtual-1 setup-settings
ok "⚙ shows the service, not the contact" "$(grep -c 'Weather service: MET' "$T/focus") $(grep -ci contact "$T/focus")" "1 0"; key $ESC $ESC
touch "$T/locked"; cp "$CONFIG" "$T/was"; contact Contact; key $ENTER; wtype x; key $ENTER; to Save >/dev/null; key $SPACE; sleep 1.5; ok "locked: nothing's changed" "$(to "keyring wasn") $(cmp "$CONFIG" "$T/was" && echo same)" "label: The keyring wasn't unlocked: nothing is changed. same"; rm "$T/locked"; key $ESC $ESC
o weather setup >/dev/null; sleep 1; to "Weather service" >/dev/null; key $SPACE; key $DOWN; key $DOWN; key $ENTER; sleep 2; to Save >/dev/null; key $SPACE; sleep 2
ok "another service: it's forgotten" "$(ls "$T/keyring") $(says bar)" ' {"left": ["clock", {"weather": {"provider": "fmi"}}], "right": ["settings"]}'; key $ESC $ESC
config <<<'{ "bar": { "left": ["clock", { "weather": { "provider": "metno", "contact": "keyring" } }], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; printf me@example.org >"$T/keyring/contact"; sleep 2
o settings section privacy >/dev/null; sleep 1; n=0; until on | grep -q "^button: Forget everything" || [ $((n += 1)) -gt 40 ]; do key $TAB; done; key $SPACE; n=0; until on | grep -q Yes || [ $((n += 1)) -gt 40 ]; do key $TAB; done; key $SPACE; sleep 2
ok "Forget everything takes it too" "$(ls "$T/keyring") $(says bar) $(says location)" ' {"left": ["clock", {"weather": {"provider": "metno"}}], "right": ["settings"]} null'; key $ESC $ESC

echo "== with the mouse"
at() { o bar pills | python3 -c 'import json, sys; print(next(round(p["x"] + p["width"] / 2) for p in json.load(sys.stdin) if p["pill"] == "weather"))'; }
point "$(at)" 17; sleep 1; shot Virtual-1 setup-hover; ok "hovered" "$(o bar pills | grep -c '"open":"peek"')" 1; point 600 600; sleep 1

echo "== a pill that moves the bar by itself"
mkdir -p "$T/config/ostrobar/pills/mover"; echo '{ "api": 1 }' >"$T/config/ostrobar/pills/mover/MoverConfig.json"
cat >"$T/config/ostrobar/pills/mover/pill" <<'P'
#!/usr/bin/env python3
import json, sys
say = lambda **m: print(json.dumps(m), flush=True)
for line in sys.stdin:
    m = json.loads(line)
    if m["msg"] == "hello":
        say(msg="hello", api=1, needs=["location"])
        say(msg="show", place={"instance": "mover"}, part="tab", view={"name": "Mover", "root": {"type": "text", "text": "m"}})
        say(msg="move", request=1, location={"name": "Away", "lat": 1, "lon": 2})
    elif m["msg"] == "kept":
        print("told:", m["outcome"], file=sys.stderr, flush=True)
P
chmod +x "$T/config/ostrobar/pills/mover/pill"; config <<<'{ "bar": { "left": ["clock", "weather", "mover"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'; sleep 3
ok "it may not" "$(grep -c 'told: refused' "$LOG") $(o location get)" "1 Teststad 10.5 20.25"
ok "nothing says where in the log" "$(grep -cE 'Testby|60\.17|24\.94|example\.org' "$LOG")" 0; ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
