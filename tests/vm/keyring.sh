# bash tests/vm/keyring.sh: the real GNOME Keyring, open and locked, and its own window that asks for the password: it has to get the
# keyboard, whatever the bar has open. In a test machine without a keyring of its own only: it makes one, and deletes it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
KEYRINGS=${XDG_DATA_HOME:-$HOME/.local/share}/keyrings
ls "$KEYRINGS"/*.keyring >/dev/null 2>&1 && { echo "there's a keyring here already: $KEYRINGS"; exit 1; }
command -v gnome-keyring-daemon >/dev/null || { echo "gnome-keyring isn't installed"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
WAIT=130
trap 'end; kill $LISTENS 2>/dev/null; pkill gcr-prompter; pkill -f gnome-keyring-daemon; sleep 1; rm -rf "${T:?}" "${KEYRINGS:?}"' EXIT
pkill -f gnome-keyring-daemon; mkdir "$T/bin"
# Stand-ins for the weather service and the place search.
cat >"$T/bin/curl" <<'C'
#!/bin/sh
url=$(grep '^url'); echo x >>"$FETCHED"
case "$url" in *geocoding*) printf '{"results": [{"name": "Testby", "latitude": 60.17, "longitude": 24.94, "country_code": "SE", "country": "Sverige"}]}\n200'; exit ;; esac
python3 -c '
import json, time
s = int(time.time() // 3600) * 3600
print(json.dumps({"timeSeries": [{"time": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(s + i * 3600)), "data": {"air_temperature": -3, "symbol_code": 1}} for i in range(48)]}), end="\n200")'
C
chmod +x "$T/bin/curl"; export PATH=$T/bin:$PATH FETCHED=$T/fetched
lock() { busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Lock ao 1 /org/freedesktop/secrets/collection/login >/dev/null; sleep 0.5; }
kept() { timeout 5 secret-tool lookup service ostrobar-place account location; }
asks() { hyprctl activewindow | grep -c 'class: gcr-prompter'; }
open() { o bar pills | grep -c '"open":"full"'; }
pick() { o weather setup >/dev/null; sleep 0.8; wtype Testby; key $ENTER; sleep 1; reach Sverige >/dev/null; key $SPACE; sleep 1.5; reach Save >/dev/null; key $SPACE; sleep 3; }
printf hemligt | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; sleep 1
config <<<'{ "bar": { "left": ["clock", "weather"], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'
begin; listen
HERE='{"name":"Testby","lat":60.17,"lon":24.94}'

echo "== open"
pick; ok "kept, without asking" "$(kept) $(asks) $(grep -c '"location": "keyring"' "$CONFIG")" "$HERE 0 1"; key $ESC $ESC

echo "== locked"
o location set Annan 1 1 >/dev/null; lock; pick; shot Virtual-1 keyring-asks; ok "it asks, with the keyboard, and the card's still open" "$(asks) $(open)" "1 1"
key $ESC; sleep 2; shot Virtual-1 keyring-cancelled; ok "cancelled: the card has the keyboard, and says so" "$(open) $(reach "keyring wasn")" "1 label: The keyring wasn't unlocked. Nothing was changed."
reach Save >/dev/null; key $SPACE; sleep 3; wtype hemligt; key $ENTER; sleep 3; shot Virtual-1 keyring-unlocked; ok "unlocked: it's kept" "$(kept) $(open)" "$HERE 1"; key $ESC $ESC
lock; o settings section privacy >/dev/null; sleep 1; reach "^button: Forget" $TAB >/dev/null; key $SPACE; reach Yes $TAB >/dev/null; key $SPACE; sleep 3
ok "⚙ lets it ask too" "$(asks)" 1; wtype hemligt; key $ENTER; sleep 3; ok "forgotten" "$(kept)$(grep -c '"location"' "$CONFIG")" 0; key $ESC $ESC

echo "== locked when the bar starts"
o location set Testby 60.17 24.94 >/dev/null; end; lock; begin; sleep 3; ok "it asks" "$(asks)" 1
wtype hemligt; key $ENTER; sleep 3; ok "and the bar knows where it is" "$(o location get)" "Testby 60.17 24.94"

echo "== nobody answers, and it's unlocked later, for another program"
# Remove the saved forecast, so that the weather fetches a new one as soon as it knows the place.
end; lock; find "$T/state" -path '*weather*' -type f -delete; begin; sleep 3; ok "it asks" "$(asks)" 1; key $ESC; sleep 3; rm -f "$FETCHED"; sleep 2; ok "the weather has no place" "$(ls "$FETCHED" 2>/dev/null)" ""
kept >"$T/other" & sleep 2; wtype hemligt; key $ENTER; ok "the weather is told, and no card was opened" "$(soon 'ls "$FETCHED" 2>/dev/null' "$FETCHED")" "$FETCHED"
ok "nobody was asked again" "$(asks)" 0
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
