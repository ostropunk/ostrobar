# bash tests/vm/services.sh: pills that run without being on the bar ("services"), and their choice in ⚙.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $UPOWER $BUS $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
{ read -r ADDRESS; read -r BUS; } < <(dbus-daemon --session --fork --print-address --print-pid)
U=org.freedesktop.UPower D=org.freedesktop.UPower.Device M=/org/freedesktop/UPower; A=$M/devices/DisplayDevice; : >"$T/changes"; : >"$T/said"
mkdir "$T/bin"; printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; export PATH=$T/bin:$PATH
config <<<'{ "bar": { "left": ["clock"], "right": ["settings"] }, "services": [{ "battery": { "warnAt": 30 } }, "lockKey"] }'
export DBUS_SYSTEM_BUS_ADDRESS=$ADDRESS
python3 "$REPO/tests/vm/service.py" $U "{\"$M\": {\"$U\": {\"OnBattery\": true}}, \"$A\": {\"$D\": {\"Type\": 2, \"IsPresent\": true, \"PowerSupply\": true, \"Percentage\": 62.0, \"State\": 2}}}" "$T/changes" & UPOWER=$!
kept() { python3 - "$CONFIG" <<'P'
import json, sys
its = json.load(open(sys.argv[1])); print(json.dumps(its.get("services")), json.dumps(its.get("extras")))
P
}
runs() { o battery get 2>&1; }
# soon WHAT IS: within 5 s
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
sleep 1; listen; begin

echo "== without being on the bar"
ok "it runs" "$(soon runs "62% · on battery")" "62% · on battery"; ok "with no tab" "$(o bar pills | grep -c '"pill":"battery"')" 0
echo "[\"$A\", \"$D\", {\"Percentage\": 29.0}]" >>"$T/changes"; ok "with its own settings: low at 30" "$(soon "wc -l <$T/said" 1)" 1
ok "one that gives nothing is said to" "$(o config problems | grep -c 'lockKey.*has no background services')" 1

echo "== in the settings"
o settings section pills; sleep 0.8; ok "nor is it listed" "$(reach "Lock key" $TAB | grep -c "Lock key")" 0; key $ESC $ESC; o settings section pills; sleep 0.8; shot Virtual-1 services
ok "it says it's only that" "$(reach "Battery" $TAB)" "button: Battery, background services only, not on the bar"; key $SPACE; sleep 0.5; shot Virtual-1 services-battery
ok "kept" "$(reach "Background services" $TAB)" "switch: Background services"; key $SPACE
ok "not any more: it stops" "$(soon "runs | grep -c '62\|29'" 0)" 0; ok "and is gone from the config" "$(kept)" '["lockKey"] null'; shot Virtual-1 services-gone
ok "it can be had again" "$(reach "services of Battery" $TAB)" "button: Add only the background services of Battery"; key $SPACE
ok "it runs" "$(soon runs "29% · on battery")" "29% · on battery"; ok "as the config says" "$(kept)" '["lockKey", "battery"] null'
key $ESC $ESC; o settings section pills; sleep 0.8; reach "Clock" $TAB >/dev/null; key $SPACE; sleep 0.5; reach "Background services" $TAB >/dev/null; key $SPACE; sleep 1
ok "one on the bar, with its extras" "$(kept)" '["lockKey", "battery", "clock"] {"clock.alarm": true}'; shot Virtual-1 services-clock; key $ESC $ESC

echo "== off the bar"
python3 - "$CONFIG" <<'P'
import json, sys
its = json.load(open(sys.argv[1])); its["bar"]["left"] = []; json.dump(its, open(sys.argv[1], "w"))
P
sleep 1.5; ok "the clock has no tab" "$(o bar pills | grep -c '"pill":"clock"')" 0; ok "and still takes an alarm" "$(o clock alarm add "$(date -d '+1 hour' +%H:%M)" >/dev/null 2>&1 && echo yes)" yes
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
