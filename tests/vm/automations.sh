# bash tests/vm/automations.sh: what happens by itself: the theme, a mode, do not disturb, what's sent to pills, programs and the night
# light, by the time, the weather and the windows. The weather's a test pill's, hyprsunset a stand-in.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS 2>/dev/null; pkill -x kitty; rm -rf "${T:?}"' EXIT
mkdir -p "$T/bin" "$T/config/ostrobar/pills"; cp -r "$REPO/tests/vm/taker" "$T/config/ostrobar/pills/"
export HEARD=$T/heard WEATHER='{"condition": "snow", "temperature": -2, "hours": []}'; : >"$HEARD"; : >"$T/night"
printf '#!/bin/sh\n[ "$1" = hyprsunset ] || exec /usr/bin/hyprctl "$@"\nshift; echo "$*" >>"%s/night"; echo ok\n' "$T" >"$T/bin/hyprctl"; chmod +x "$T/bin/hyprctl"; export PATH=$T/bin:$PATH
opens() { timeout 5 hyprctl eval "hl.exec_cmd(\"kitty --class $1\", { workspace = \"$2\" })" >/dev/null; }
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
now() { o automations now; }
# conf AUTOMATIONS [MORE]: writes a config
conf() { config <<<"{ \"theme\": \"everforest/dark\", \"bar\": { \"left\": [\"taker\"], \"right\": [\"notification\"] }, \"modes\": { \"work\": { \"overlay\": true } },
  \"extras\": { \"taker.good\": true, \"notification.dnd\": true }, \"automations\": [$1] ${2:-} }"; }
units() { systemctl --user list-units --plain --no-legend 'ostrobar-automation-*' | wc -l; }
P=$(date -d '-1 hour' +%H:%M) N=$(date -d '+1 hour' +%H:%M)
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "1" })' >/dev/null

echo "== by the time"
conf "{ \"from\": \"$N\", \"to\": \"$P\", \"variant\": \"dark\", \"dnd\": false }, { \"from\": \"$P\", \"to\": \"$N\", \"variant\": \"light\", \"dnd\": true, \"mode\": \"work\", \"set\": { \"text/plain\": 30 } }"
begin
ok "the theme" "$(soon 'o theme get' everforest/light)" everforest/light; ok "do not disturb" "$(soon 'o notification dndState' on)" on; ok "a mode" "$(soon 'o mode get' work)" work
ok "a setting, to the pill that takes it" "$(grep -c '^taker.good from automations: text/plain 30' "$HEARD")" 1; shot Virtual-1 automations
ok "they're said" "$(now)" "light until $N (automation 2) · mode work until $N (automation 2) · do-not-disturb on until $N (automation 2) · text/plain 30 until $N (automation 2)"
o theme dark >/dev/null; o notification setDnd false >/dev/null; o mode set off >/dev/null; now >/dev/null; sleep 1
ok "what's changed by hand holds" "$(o theme get) $(o notification dndState) $(o mode get)" "everforest/dark off none (by hand)"
end; begin; sleep 1.5; ok "after a restart too" "$(o theme get) $(o notification dndState)" "everforest/dark off"; ok "and nothing's sent twice" "$(grep -c '^taker.good from auto' "$HEARD")" 1
o notification setDnd true >/dev/null; conf ""; ok "over: taken back" "$(soon "grep -c '^withdrawn automations:' $HEARD" 1) $(soon 'o notification dndState' off) $(o mode get)" "1 off none"; ok "none" "$(now)" "no automations"

echo "== by the weather and the windows"
conf "{ \"weather\": \"rain\", \"variant\": \"dark\" }, { \"weather\": [\"snow\"], \"temperature\": { \"below\": 0 }, \"variant\": \"light\" }"
ok "the weather, as a pill says" "$(soon 'o theme get' everforest/light)" everforest/light; ok "it's said too" "$(now | grep -o '(snow.*')" "(snow, -2 °C)"
conf "{ \"app\": \"^steam\$\", \"launch\": \"sleep 600\", \"close\": true }"; sleep 1.5; ok "no such window: nothing" "$(units)" 0
opens steam "3 silent"; ok "a window: a program starts" "$(soon units 1)" 1; now >/dev/null; sleep 0.5; end; begin; sleep 1.5; ok "once, over a restart" "$(units)" 1
pkill -x kitty; ok "the window goes: it's stopped" "$(soon units 0)" 0

echo "== the night light"
conf '{ "nightLight": 3500 }' ', "nightLightExceptions": { "apps": ["^krita"], "fullscreen": true }'
ok "warm" "$(soon "tail -1 $T/night" 'temperature 3500')" "temperature 3500"; opens krita 1; ok "not where colours matter" "$(soon "tail -1 $T/night" identity)" identity; ok "and why" "$(now | grep -o 'paused.*)')" "paused (krita) until $(date -d tomorrow +00:00) (automation 1)"
pkill -x kitty; ok "warm again" "$(soon "tail -1 $T/night" 'temperature 3500')" "temperature 3500"
ok "paused by hand" "$(o automations pause) $(soon "tail -1 $T/night" identity)" "paused identity"; ok "and back" "$(o automations setPause false) $(soon "tail -1 $T/night" 'temperature 3500')" "back temperature 3500"
conf '{ "nightLight": 3500 }' ', "automationsOn": false'; ok "switched off" "$(soon "tail -1 $T/night" identity) $(now)" "identity off"; ok "no night light to pause" "$(o automations pause)" "no night light now"

echo "== the switch in ⚙"
conf "{ \"from\": \"$P\", \"to\": \"$N\", \"variant\": \"light\", \"dnd\": true }"; python3 - "$CONFIG" <<'C'
import sys; p = sys.argv[1]; s = open(p).read(); open(p, "w").write(s.replace('"right": [', '"right": ["settings", ', 1))
C
sleep 1.5; listen; o settings section theme; sleep 0.8; n=0; until on | grep -q 'Follow the automations' || [ $((n += 1)) -gt 70 ]; do key $TAB; done; ok "past the themes, with Tab" "$(on | grep -o 'Follow the automations')" "Follow the automations"; shot Virtual-1 switch
key $SPACE; ok "off: it's written" "$(soon "grep -c '\"automationsOn\": false' $CONFIG" 1) $(now)" "1 off"; sleep 0.8; shot Virtual-1 switch-off; ok "still on it" "$(on | grep -c 'Follow the automations')" 1
key $SPACE; ok "on again: nothing left of one's own" "$(soon "grep -c automationsOn $CONFIG" 0)" 0; sleep 0.8; shot Virtual-1 switch-on; ok "and they're followed" "$(now | grep -c 'light until')" 1; key $ESC $ESC; kill $LISTENS 2>/dev/null

echo "== mistakes"
conf '{ "from": "noon", "to": "13:00", "dnd": true }, { "from": "10:00" }, { "from": "sunset", "to": "sunrise", "dnd": true }, { "mode": "nope" }'; sleep 1.5; now >/dev/null
ok "each is said" "$(grep -c 'config: automation' "$LOG")" 4
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-190 | head
echo "$BAD failed"
