# bash tests/vm/bluetooth.sh: the devices, with a bus and a BlueZ of its own: the computer's Bluetooth is left alone.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $BLUEZ $BUS $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
{ read -r ADDRESS; read -r BUS; } < <(dbus-daemon --session --fork --print-address --print-pid)
A=org.bluez.Adapter1 D=org.bluez.Device1 B=org.bluez.Battery1 H=/org/bluez/hci0; : >"$T/changes"; : >"$T/asked"
device() { echo "{\"$D\": {\"Alias\": \"$1\", \"Icon\": \"$2\", \"Paired\": $3, \"Bonded\": $3, \"Connected\": $4}${5:+, \"$B\": {\"Percentage\": $5\}}}"; }
change() { echo "$1" >>"$T/changes"; sleep 0.8; }
asked() { paste -sd';' "$T/asked"; : >"$T/asked"; }
says() { o bar navTo bluetooth >/dev/null; sleep 0.6; on; key $ESC; }
# soon PATTERN: checks that the keyboard is on something called PATTERN within 3 s
soon() { for _ in $(seq 30); do [ "$(on)" = "$1" ] && break; sleep 0.1; done; on; }
printf '#!/bin/sh\necho "$0 $*" | sed "s,.*/,," >"%s/started"\n' "$T" >"$T/manage"; chmod +x "$T/manage"
config <<C
{ "bar": { "left": [{ "bluetooth": { "manager": "$T/manage --here" } }] }, "hoverPeek": true }
C
export DBUS_SYSTEM_BUS_ADDRESS=$ADDRESS
python3 "$REPO/tests/vm/service.py" org.bluez "{\"/\": {}, \"$H\": {\"$A\": {\"Powered\": true}}, \"$H/1\": $(device Headset audio-headset true false), \"$H/2\": $(device Mouse input-mouse true true 45), \"$H/3\": $(device Stranger phone false false)}" "$T/changes" >>"$T/asked" & BLUEZ=$!
sleep 1; listen; begin

echo "== the tab"
ok "what's connected, and its battery" "$(says)" "button: Bluetooth, Mouse: 45%"; point 600 600; shot Virtual-1 bluetooth
change "[\"$H/2\", \"$B\", {\"Percentage\": 12}]"; ok "the battery falls" "$(says)" "button: Bluetooth, Mouse: 12%"; shot Virtual-1 bluetooth-low
change "[\"$H/2\", \"$B\", null]"; ok "it tells no more" "$(says)" "button: Bluetooth, Mouse"
change "[\"$H/2\", \"$B\", {\"Percentage\": 80}]"; ok "and again" "$(says)" "button: Bluetooth, Mouse: 80%"

echo "== the card"
click 25 17; sleep 0.8; shot Virtual-1 bluetooth-card
ok "only those that are paired" "$(reach "Connect: Headset" $TAB)" "button: Connect: Headset"
key $LEFT; ok "each read as one" "$(on)" "label: Headset, not connected"; key $UP; ok "with its battery" "$(on)" "label: Mouse, connected, 80%"
reach "button: Connect: Headset" $TAB >/dev/null
key $SPACE; sleep 0.3; shot Virtual-1 bluetooth-busy; key $SPACE; ok "asked once" "$(asked)" "connect $H/1"
ok "connected: the keyboard's still on it" "$(soon "button: Disconnect: Headset")" "button: Disconnect: Headset"
key $UP; ok "and where it was: after the mouse" "$(on)" "button: Disconnect: Mouse"; reach "Disconnect: Headset" $TAB >/dev/null
key $SPACE; ok "and disconnected" "$(soon "button: Connect: Headset") $(asked)" "button: Connect: Headset disconnect $H/1"
change "[\"$H/4\", \"$D\", {\"Alias\": \"Pad\", \"Icon\": \"input-gaming\", \"Paired\": true, \"Connected\": false}]"
ok "a new one is announced" "$(announced)" "new: Pad"; ok "one that's paired meanwhile" "$(reach ": Pad" $TAB)" "button: Connect: Pad"; key $UP; ok "comes last" "$(on)" "button: Connect: Headset"; change "[\"$H/4\", \"$D\", null]"
ok "unpaired, and that isn't" "$(announced)" ""; ok "the others stay put" "$(on)" "button: Connect: Headset"; key $DOWN; ok "and it's there, with nothing to press" "$(on)" "label: Pad, not connected"; shot Virtual-1 bluetooth-gone
reach "toggle button: Bluetooth" $TAB >/dev/null; key $SPACE; sleep 0.5; ok "off" "$(asked)" "set $H Powered 0"; sleep 0.5; shot Virtual-1 bluetooth-off
key $SPACE; sleep 0.5; ok "on" "$(asked)" "set $H Powered 1"
reach "Bluetooth settings" $TAB >/dev/null; key $SPACE; sleep 0.8; ok "the program for pairing" "$(cat "$T/started") $(open)" "manage --here "

echo "== gone and back"
kill $BLUEZ; sleep 1; ok "BlueZ ends" "$(says)" "button: Bluetooth, off"; point 600 600
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
