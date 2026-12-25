# bash tests/vm/keyring.sh: the real GNOME Keyring, open and locked, and its own window that asks for the password: it has to get the
# keyboard, whatever the bar has open. In a test machine without a keyring of its own only: it makes one, and deletes it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
KEYRING_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/keyrings
ls "$KEYRING_DIR"/*.keyring >/dev/null 2>&1 && { echo "there's a keyring here already: $KEYRING_DIR"; exit 1; }
command -v gnome-keyring-daemon >/dev/null || { echo "gnome-keyring isn't installed"; exit 1; }
. "$(dirname "$0")/probe.sh"
COMMAND_TIMEOUT=130
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; pkill gcr-prompter; pkill -f gnome-keyring-daemon; sleep 1; rm -rf "${TEST_DIR:?}" "${KEYRING_DIR:?}"' EXIT
pkill -f gnome-keyring-daemon; mkdir "$TEST_DIR/bin"
# Stand-ins for the weather service and the place search.
cat >"$TEST_DIR/bin/curl" <<'C'
#!/bin/sh
url=$(grep '^url'); echo x >>"$FETCH_LOG"
case "$url" in *geocoding*) printf '{"results": [{"name": "Testby", "latitude": 60.17, "longitude": 24.94, "country_code": "SE", "country": "Sverige"}]}\n200'; exit ;; esac
python3 -c '
import json, time
hour_start = int(time.time() // 3600) * 3600
print(json.dumps({"timeSeries": [{"time": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(hour_start + i * 3600)), "data": {"air_temperature": -3, "symbol_code": 1}} for i in range(48)]}), end="\n200")'
C
chmod +x "$TEST_DIR/bin/curl"; export PATH=$TEST_DIR/bin:$PATH FETCH_LOG=$TEST_DIR/fetched
lock_keyring() { busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Lock ao 1 /org/freedesktop/secrets/collection/login >/dev/null; sleep 0.5; }
saved_location() { timeout 5 secret-tool lookup service ostrobar-place account location; }
prompt_count() { timeout 5 hyprctl clients | grep -c 'class: gcr-prompter'; }
prompt_has_keyboard() { timeout 5 hyprctl activewindow | grep -c 'class: gcr-prompter'; }
is_card_open() { ostrobar bar pills | grep -c '"open":"full"'; }
save_testby() { ostrobar weather setup >/dev/null; sleep 0.8; wtype Testby; press_key $ENTER; sleep 1; move_focus_to Sverige >/dev/null; press_key $SPACE; sleep 1.5; move_focus_to Save >/dev/null; press_key $SPACE; sleep 3; }
printf hemligt | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; sleep 1
write_config <<<'{ "bar": { "left": ["clock", "weather"], "right": ["settings"] }, "location": { "name": "Teststad", "lat": 10.5, "lon": 20.25 } }'
start_bar; record_focus
TESTBY_JSON='{"name":"Testby","lat":60.17,"lon":24.94}'

echo "== open"
save_testby; expect "kept, without asking" "$(saved_location) $(prompt_count) $(grep -c '"location": "keyring"' "$CONFIG")" "$TESTBY_JSON 0 1"; press_key $ESC $ESC

echo "== locked"
ostrobar location set Annan 1 1 >/dev/null; lock_keyring; save_testby; screenshot Virtual-1 keyring-asks; expect "it asks, with the keyboard, and the card's still open" "$(prompt_count) $(prompt_has_keyboard) $(is_card_open)" "1 1 1"
press_key $ESC; expect_output_soon "cancelled: a screen reader is told" 'cat "$TEST_DIR/focus"' "^said: .*The keyring wasn't unlocked. Nothing was changed."; screenshot Virtual-1 keyring-cancelled
expect "the card has the keyboard, still on Save" "$(is_card_open) $(focused)" "1 button: Save"; expect "and the card says so too" "$(move_focus_to "keyring wasn" $UP)" "label: The keyring wasn't unlocked. Nothing was changed."
move_focus_to Save >/dev/null; press_key $SPACE; sleep 3; wtype hemligt; press_key $ENTER; sleep 3; screenshot Virtual-1 keyring-unlocked; expect "unlocked: it's kept" "$(saved_location) $(is_card_open)" "$TESTBY_JSON 1"; press_key $ESC $ESC
lock_keyring; ostrobar settings section privacy >/dev/null; sleep 1; move_focus_to "^button: Forget" $TAB >/dev/null; press_key $SPACE; move_focus_to Yes $TAB >/dev/null; press_key $SPACE; sleep 3
expect "⚙ lets it ask too" "$(prompt_count)" 1; wtype hemligt; press_key $ENTER; sleep 3; expect "Forget removes the place from both the keyring and the config" "$(saved_location)$(grep -c '"location"' "$CONFIG")" 0; press_key $ESC $ESC

echo "== locked when the bar starts"
ostrobar location set Testby 60.17 24.94 >/dev/null; stop_bar; lock_keyring; start_bar; sleep 3; expect "the keyring asks for its password when the bar starts" "$(prompt_count)" 1
wtype hemligt; press_key $ENTER; sleep 3; expect "and the bar knows where it is" "$(ostrobar location get)" "Testby 60.17 24.94"

echo "== nobody answers, and it's unlocked later, for another program"
# Remove the saved forecast, so that the weather fetches a new one as soon as it knows the place.
stop_bar; lock_keyring; find "$TEST_DIR/state" -path '*weather*' -type f -delete; start_bar; sleep 3; expect "the keyring asks for its password when the bar starts (cancelled this time)" "$(prompt_count)" 1; press_key $ESC; sleep 3; rm -f "$FETCH_LOG"; sleep 2; expect "the weather has no place" "$(ls "$FETCH_LOG" 2>/dev/null)" ""
saved_location >"$TEST_DIR/other" & sleep 2; wtype hemligt; press_key $ENTER; expect "the weather is told, and no card was opened" "$(wait_until 'ls "$FETCH_LOG" 2>/dev/null' "$FETCH_LOG")" "$FETCH_LOG"
expect "nobody was asked again" "$(prompt_count)" 0
finish 'the place isn.t in the keyring'
