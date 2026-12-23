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
# soon WHAT IS: waits for a value for up to 5 s
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
sleep 1; listen; begin

echo "== without being on the bar"
ok "it runs" "$(soon runs "62% · on battery")" "62% · on battery"; ok "with no tab" "$(o bar pills | grep -c '"pill":"battery"')" 0
echo "[\"$A\", \"$D\", {\"Percentage\": 29.0}]" >>"$T/changes"; ok "with its own settings: low at 30" "$(soon "wc -l <$T/said" 1)" 1
ok "one that gives nothing is said to" "$(o config problems | grep -c 'lockKey.*can.t run in the background')" 1

echo "== in the settings"
o settings section pills; sleep 0.8; shot Virtual-1 services
ok "it says it's only that" "$(reach "Battery" $TAB)" "button: Battery, in the background, not on the bar"; key $SPACE; sleep 0.5; shot Virtual-1 services-battery
ok "kept" "$(reach "Keep working in the background" $TAB)" "switch: Keep working in the background"; key $SPACE
ok "not any more: it stops" "$(soon "runs | grep -c '62\|29'" 0)" 0; ok "and is gone from the config" "$(kept)" '["lockKey"] null'; shot Virtual-1 services-gone
ok "it can be had again" "$(reach "Run Battery" $TAB)" "button: Run Battery in the background, without adding it to the bar"; key $SPACE
ok "it runs" "$(soon runs "29% · on battery")" "29% · on battery"; ok "as the config says" "$(kept)" '["lockKey", "battery"] null'
key $ESC $ESC; o settings section pills; sleep 0.8; reach "Clock" $TAB >/dev/null; key $SPACE; sleep 0.5; reach "Keep working in the background" $TAB >/dev/null; key $SPACE; sleep 1
ok "one on the bar, with its extras" "$(kept)" '["lockKey", "battery", "clock"] {"clock.alarm": true}'; shot Virtual-1 services-clock; key $ESC $ESC

echo "== put on the bar, and taken away"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s/terminal"\n' "$T" >"$T/bin/kitty"; chmod +x "$T/bin/kitty"
end; config <<<'{ "bar": { "left": ["clock"], "right": ["settings"], "side": { "left": { "top": [] } } } }'; export TERMINAL=kitty; begin; listen; TABS=120
ran() { n=0; until [ -s "$T/terminal" ] || [ $((n += 1)) -gt 25 ]; do sleep 0.2; done; tail -${1:-3} "$T/terminal" | paste -sd' '; rm -f "$T/terminal"; }
o settings section pills; sleep 1; to "button: Add Battery"; key $SPACE; sleep 0.4; shot Virtual-1 services-where
to "button: Add Battery: the left side bar"; key $SPACE; sleep 0.4; to "button: Add Battery: middle"; shot Virtual-1 services-row; key $SPACE; ok "a terminal, for that row" "$(ran)" "--add battery bar/side/left/middle"
o settings section pills; sleep 1; to "button: Add Battery"; key $SPACE; sleep 0.4; to "button: Cancel"; key $SPACE; sleep 0.4; to "button: Add Battery"
o settings section pills; sleep 1; to "button: Clock*"; key $SPACE; sleep 0.5; to "button: Clock: Remove from the bar"; key $SPACE; ok "a terminal, to take it away" "$(ran 2)" "--remove clock"
config <<<'{ "bar": { "left": ["clock"], "right": ["settings"] }, "services": ["lockKey", "battery", "clock"], "extras": { "clock.alarm": true } }'; sleep 1.5

echo "== off the bar"
python3 - "$CONFIG" <<'P'
import json, sys
its = json.load(open(sys.argv[1])); its["bar"]["left"] = []; json.dump(its, open(sys.argv[1], "w"))
P
sleep 1.5; ok "the clock has no tab" "$(o bar pills | grep -c '"pill":"clock"')" 0; ok "and still takes an alarm" "$(o clock alarm add "$(date -d '+1 hour' +%H:%M)" >/dev/null 2>&1 && echo yes)" yes
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
