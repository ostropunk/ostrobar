# bash tests/vm/battery.sh: a laptop's battery and the power profiles, with a bus and services of its own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $UPOWER $PROFILES $BUS $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
{ read -r ADDRESS; read -r BUS; } < <(dbus-daemon --session --fork --print-address --print-pid)
U=org.freedesktop.UPower D=org.freedesktop.UPower.Device M=/org/freedesktop/UPower P=org.freedesktop.UPower.PowerProfiles; A=$M/devices/DisplayDevice
: >"$T/changes"; : >"$T/none"; : >"$T/asked"; : >"$T/said"
change() { echo "$1" >>"$T/changes"; sleep 0.8; }
says() { o bar navTo battery >/dev/null; sleep 0.6; on; key $ESC; }
mkdir "$T/bin"; printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; export PATH=$T/bin:$PATH
config <<<'{ "bar": { "left": ["battery", "clock"] }, "hoverPeek": true }'
export DBUS_SYSTEM_BUS_ADDRESS=$ADDRESS
its='"Type": 2, "IsPresent": true, "PowerSupply": true, "Percentage": 62.0, "State": 2, "TimeToEmpty": 8100, "TimeToFull": 0, "EnergyRate": 8.24'
python3 "$REPO/tests/vm/service.py" $U "{\"$M\": {\"$U\": {\"OnBattery\": true}}, \"$A\": {\"$D\": {$its}}, \"$M/devices/mouse\": {\"$D\": {\"Type\": 5, \"IsPresent\": true, \"PowerSupply\": false, \"Capacity\": 50.0}}, \"$M/devices/battery_BAT0\": {\"$D\": {$its, \"Capacity\": 91.4}}}" "$T/changes" & UPOWER=$!
python3 "$REPO/tests/vm/service.py" $P "{\"$M/PowerProfiles\": {\"$P\": {\"ActiveProfile\": \"balanced\", \"Profiles\": [\"power-saver\", \"balanced\"]}}}" "$T/none" >"$T/asked" & PROFILES=$!
sleep 1; listen; begin

echo "== the tab"
ok "its level" "$(says)" "button: Battery, 62%, on battery"; ok "from outside" "$(o battery get)" "62% · on battery · 2 hours 15 minutes left"

echo "== the card"
point 600 600; click 25 17; sleep 0.8; shot Virtual-1 battery
ok "what it draws, and its health" "$(reach health $UP)" "label: 8.2 watts · battery health 91%"
ok "the profiles there are" "$(reach "Power saver" >/dev/null; reach Balanced $RIGHT)" "toggle button: Balanced"; ok "no others" "$(reach Performance $TAB | grep -c Performance)" 0
reach "Power saver" $TAB >/dev/null; key $SPACE; sleep 0.5; ok "one is chosen" "$(cat "$T/asked")" "set $M/PowerProfiles ActiveProfile power-saver"; shot Virtual-1 battery-saver; key $ESC; point 600 600

echo "== low, and charging"
ok "nothing's said yet" "$(cat "$T/said")" ""
change "[\"$A\", \"$D\", {\"Percentage\": 10.0}]"; change "[\"$A\", \"$D\", {\"Percentage\": 9.0}]"; shot Virtual-1 battery-low
ok "it's said, once" "$(cat "$T/said")" "-a ostrobar -i battery-caution -u critical -- The battery is low 10% left. Plug in the charger."
change "[\"$M\", \"$U\", {\"OnBattery\": false}]"; change "[\"$A\", \"$D\", {\"State\": 1, \"TimeToFull\": 3600}]"
ok "charging" "$(says)" "button: Battery, 9%, charging"; ok "until it's full" "$(o battery get)" "9% · charging · full in 1 hour"; shot Virtual-1 battery-charging
change "[\"$M\", \"$U\", {\"OnBattery\": true}]"; change "[\"$A\", \"$D\", {\"State\": 2}]"; ok "and low again" "$(wc -l <"$T/said")" 2

echo "== none"
change "[\"$A\", \"$D\", {\"IsPresent\": false}]"; ok "it isn't there" "$(o battery get) $(o bar pills | grep -c '"pill":"battery"')" "no battery 0"
change "[\"$A\", \"$D\", {\"IsPresent\": true}]"; ok "and back" "$(o bar pills | grep -c '"pill":"battery"')" 1
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
