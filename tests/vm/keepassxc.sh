# bash tests/vm/keepassxc.sh: the real KeePassXC as the keyring: it starts after the bar, asks the user in a window of its own, and says
# nothing until they've answered. In a test machine only: GNOME Keyring is kept away meanwhile. Its database is made here.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
command -v keepassxc >/dev/null || { echo "keepassxc isn't installed"; exit 1; }
pgrep -x keepassxc >/dev/null && { echo "KeePassXC is in use here"; exit 1; }
. "$(dirname "$0")/probe.sh"
SERVICE_FILE=/usr/share/dbus-1/services/org.freedesktop.secrets.service; GNOME_UNITS="gnome-keyring-daemon.socket gnome-keyring-daemon.service"
reload_dbus_config() { busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig; }
trap 'stop_bar; pkill -x keepassxc; [ -e $SERVICE_FILE.off ] && sudo mv $SERVICE_FILE.off $SERVICE_FILE; systemctl --user unmask --runtime $GNOME_UNITS >/dev/null 2>&1; reload_dbus_config; rm -rf "${TEST_DIR:?}"' EXIT
[ -e $SERVICE_FILE ] && sudo mv $SERVICE_FILE $SERVICE_FILE.off; systemctl --user mask --runtime --now $GNOME_UNITS >/dev/null 2>&1; reload_dbus_config; pkill -f gnome-keyring-daemon; sleep 0.5
export PATH=$TEST_DIR/bin:$PATH; mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho x >>"%s"\nexit 1\n' "$TEST_DIR/fetched" >"$TEST_DIR/bin/curl"; chmod +x "$TEST_DIR/bin/curl"
python3 - "$TEST_DIR" <<'P'
import base64, sys, uuid
group = uuid.uuid4()
encode_uuid = lambda identifier: base64.b64encode(identifier.bytes).decode()
def entry(account, place):
    fields = {"Title": account, "Password": place, "service": "ostrobar-place", "account": account}
    return f"<Entry><UUID>{encode_uuid(uuid.uuid4())}</UUID>" + "".join(f"<String><Key>{key}</Key><Value>{value}</Value></String>" for key, value in fields.items()) + "</Entry>"
entries = entry("location", '{"name":"Testby","lat":60.17,"lon":24.94}') + entry("home", '{"name":"Hemma","lat":61.5,"lon":25.5}')
open(sys.argv[1] + "/database.xml", "w").write(f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><KeePassFile><Meta><DatabaseName>test</DatabaseName><CustomData><Item>
<Key>FDO_SECRETS_EXPOSED_GROUP</Key><Value>{{{group}}}</Value></Item></CustomData></Meta><Root><Group><UUID>{encode_uuid(group)}</UUID><Name>Root</Name>
{entries}</Group></Root></KeePassFile>""")
P
printf 'hemligt\nhemligt\n' | keepassxc-cli import -q -p "$TEST_DIR/database.xml" "$TEST_DIR/database.kdbx" 2>/dev/null
printf '[General]\nConfigVersion=2\nUpdateCheckMessageShown=true\nMinimizeAfterUnlock=false\n[FdoSecrets]\nEnabled=true\nConfirmAccessItem=false\n[GUI]\nCheckForUpdates=false\n' >"$TEST_DIR/keepassxc.ini"
printf '[Security]\nQuickUnlock=false\n' >"$TEST_DIR/local.ini"
start_keepassxc() { keepassxc --config "$TEST_DIR/keepassxc.ini" --localconfig "$TEST_DIR/local.ini" "$TEST_DIR/database.kdbx" >/dev/null 2>&1 & disown; }
prompt_count() { timeout 5 hyprctl clients -j | grep -c '"title": "Unlock Database'; }
failed_lookup_count() { grep -c "isn't in the keyring" "$BAR_LOG"; }
# The weather only fetches something once it has been told the place.
is_weather_fetched() { [ -s "$TEST_DIR/fetched" ] && echo 1 || echo 0; }
unlock_database() { wtype hemligt; press_key $ENTER; }
write_config <<<'{ "bar": { "left": ["clock", "weather", "capture"] }, "location": "keyring", "home": "keyring" }'

echo "== it starts after the bar"
start_bar; expect "nobody's asked: there's no keyring" "$(prompt_count)" 0
start_keepassxc; expect "it asks once it's there" "$(wait_until prompt_count 1 100)" 1; ASKED_AT=$SECONDS; screenshot Virtual-1 keepassxc-asks

echo "== unlocked later than D-Bus waits for an answer"
sleep $((27 - (SECONDS - ASKED_AT))); expect "its window is there, and only one" "$(prompt_count)" 1
unlock_database; expect "the window that asks closes when the password is right" "$(wait_until prompt_count 0)" 0; expect "and the bar knows where it is" "$(wait_until 'ostrobar location get' "Testby 60.17 24.94")" "Testby 60.17 24.94"; expect "and the home, read at the same time" "$(ostrobar location getHome)" "Hemma 61.5 25.5"
expect "only the two lookups before KeePassXC started have failed" "$(failed_lookup_count)" 2

echo "== locked when a place is kept"
keepassxc --lock >/dev/null 2>&1; sleep 1
echo Annan >"$TEST_DIR/set-place"; ostrobar location set "$(cat "$TEST_DIR/set-place")" 1 2 >"$TEST_DIR/set" 2>&1 & SET_PID=$!
expect "KeePassXC asks when a place is kept while it's locked" "$(wait_until prompt_count 1 100)" 1; sleep 0.5; screenshot Virtual-1 keepassxc-locked; unlock_database; expect "the window closes after the password, when a place is kept" "$(wait_until prompt_count 0)" 0; screenshot Virtual-1 keepassxc-kept; wait $SET_PID; cat "$TEST_DIR/set"
expect "kept there, not in config.json" "$(grep -c '"location": "keyring"' "$CONFIG")" 1; expect_none "nor in any other file of the bar's" Annan "$TEST_DIR/set-place" "$TEST_DIR/config" "$TEST_DIR/state"; expect "the new one" "$(ostrobar location get)" "Annan 1 2"

echo "== the bar's updated while it's locked"
running_version() { [ "$(stat -Lc %i "/proc/$BAR_PID/exe")" = "$(stat -c %i "$BIN")" ] && echo new || echo old; }
replace_program() { cp "$BIN" "$BIN.new"; mv "$BIN.new" "$BIN"; }
keepassxc --lock >/dev/null 2>&1; sleep 1; replace_program; expect "the new one runs" "$(wait_until running_version new)" new; sleep 3; screenshot Virtual-1 keepassxc-updated
expect "an update of the bar while it's locked asks nothing" "$(prompt_count)" 0; expect "it knows the place still" "$(ostrobar location get)" "Annan 1 2"
ostrobar capture toggle >/dev/null; sleep 2; expect "nor by the card that only wants to know if there's a stream address" "$(prompt_count) $(pgrep -xc busctl)" "0 0"; press_key $ESC
expect_none "that isn't shown to other programs" Annan "$TEST_DIR/set-place" <(tr '\0' '\n' </proc/$BAR_PID/environ); expect "nor given to it as input" "$(readlink /proc/$BAR_PID/fd/0)" /dev/null

echo "== updated while the user's asked"
"$BIN" restart; expect "their own restart reads it anew" "$(wait_until prompt_count 1 100)" 1; replace_program; sleep 4
expect "the update waits" "$(running_version), $(prompt_count)" "old, 1"; unlock_database; expect "until they've answered" "$(wait_until running_version new)" new; sleep 3
expect "one window, and it's gone" "$(prompt_count) $(pgrep -xc busctl)" "0 0"; expect "it knows the place" "$(ostrobar location get)" "Annan 1 2"

echo "== nobody answers"
keepassxc --lock >/dev/null 2>&1; sleep 1; "$BIN" restart; expect "KeePassXC asks when the bar is restarted while it's locked (nobody answers)" "$(wait_until prompt_count 1 100)" 1; expect "a program waits for the answer meanwhile" "$(pgrep -xc busctl | sed 's/^[1-9].*/some/')" some; sleep 1; pkill -x busctl; sleep 1; replace_program
expect "updated after that" "$(wait_until running_version new)" new; sleep 3; expect "it doesn't ask again" "$(pgrep -xc busctl)" 0; unlock_database; expect "the window still answers" "$(wait_until prompt_count 0)" 0

echo "== nobody answers, and it's unlocked later"
keepassxc --lock >/dev/null 2>&1; sleep 1; "$BIN" restart; expect "KeePassXC asks when the bar is restarted while it's locked (unlocked later)" "$(wait_until prompt_count 1 100)" 1; sleep 1; FAILED_BEFORE=$(failed_lookup_count); rm -f "$TEST_DIR/fetched"; pkill -x busctl
expect "it gives up" "$(wait_until failed_lookup_count $((FAILED_BEFORE + 2)) 150)" $((FAILED_BEFORE + 2)); expect "the weather has no place" "$(is_weather_fetched)" 0
unlock_database; expect "the right password closes KeePassXC's window" "$(wait_until prompt_count 0)" 0; expect "the weather is told, and no card was opened" "$(wait_until is_weather_fetched 1)" 1; sleep 2
expect "nobody was asked again, nothing's read for ever" "$(prompt_count) $(failed_lookup_count)" "0 $((FAILED_BEFORE + 2))"
finish 'the place isn.t in the keyring' 'weather: SMHI: curl: exit status: 1'
