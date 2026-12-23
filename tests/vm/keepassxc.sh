# bash tests/vm/keepassxc.sh: the real KeePassXC as the keyring: it starts after the bar, asks the user in a window of its own, and says
# nothing until they've answered. In a test machine only: GNOME Keyring is kept away meanwhile. Its database is made here.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
command -v keepassxc >/dev/null || { echo "keepassxc isn't installed"; exit 1; }
pgrep -x keepassxc >/dev/null && { echo "KeePassXC is in use here"; exit 1; }
. "$(dirname "$0")/probe.sh"
SERVICE=/usr/share/dbus-1/services/org.freedesktop.secrets.service; GNOMES="gnome-keyring-daemon.socket gnome-keyring-daemon.service"
bus() { busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig; }
trap 'end; pkill -x keepassxc; [ -e $SERVICE.off ] && sudo mv $SERVICE.off $SERVICE; systemctl --user unmask --runtime $GNOMES >/dev/null 2>&1; bus; rm -rf "${T:?}"' EXIT
[ -e $SERVICE ] && sudo mv $SERVICE $SERVICE.off; systemctl --user mask --runtime --now $GNOMES >/dev/null 2>&1; bus; pkill -f gnome-keyring-daemon; sleep 0.5
export PATH=$T/bin:$PATH; mkdir "$T/bin"; printf '#!/bin/sh\necho x >>"%s"\nexit 1\n' "$T/fetched" >"$T/bin/curl"; chmod +x "$T/bin/curl"
python3 - "$T" <<'P'
import base64, sys, uuid
group = uuid.uuid4()
code = lambda one: base64.b64encode(one.bytes).decode()
def entry(account, place):
    says = {"Title": account, "Password": place, "service": "ostrobar-place", "account": account}
    return f"<Entry><UUID>{code(uuid.uuid4())}</UUID>" + "".join(f"<String><Key>{key}</Key><Value>{value}</Value></String>" for key, value in says.items()) + "</Entry>"
entries = entry("location", '{"name":"Testby","lat":60.17,"lon":24.94}') + entry("home", '{"name":"Hemma","lat":61.5,"lon":25.5}')
open(sys.argv[1] + "/kept.xml", "w").write(f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><KeePassFile><Meta><DatabaseName>test</DatabaseName><CustomData><Item>
<Key>FDO_SECRETS_EXPOSED_GROUP</Key><Value>{{{group}}}</Value></Item></CustomData></Meta><Root><Group><UUID>{code(group)}</UUID><Name>Root</Name>
{entries}</Group></Root></KeePassFile>""")
P
printf 'hemligt\nhemligt\n' | keepassxc-cli import -q -p "$T/kept.xml" "$T/kept.kdbx" 2>/dev/null
printf '[General]\nConfigVersion=2\nUpdateCheckMessageShown=true\nMinimizeAfterUnlock=false\n[FdoSecrets]\nEnabled=true\nConfirmAccessItem=false\n[GUI]\nCheckForUpdates=false\n' >"$T/keepassxc.ini"
printf '[Security]\nQuickUnlock=false\n' >"$T/local.ini"
starts() { keepassxc --config "$T/keepassxc.ini" --localconfig "$T/local.ini" "$T/kept.kdbx" >/dev/null 2>&1 & disown; }
asks() { timeout 5 hyprctl clients -j | grep -c '"title": "Unlock Database'; }
gave_up() { grep -c "isn't in the keyring" "$LOG"; }
# The weather only fetches something once it has been told the place.
told() { [ -s "$T/fetched" ] && echo 1 || echo 0; }
unlock() { wtype hemligt; key $ENTER; }
config <<<'{ "bar": { "left": ["clock", "weather", "capture"] }, "location": "keyring", "home": "keyring" }'

echo "== it starts after the bar"
begin; ok "nobody's asked: there's no keyring" "$(asks)" 0
starts; ok "it asks once it's there" "$(soon asks 1 100)" 1; ASKED=$SECONDS; shot Virtual-1 keepassxc-asks

echo "== unlocked later than D-Bus waits for an answer"
sleep $((27 - (SECONDS - ASKED))); ok "its window is there, and only one" "$(asks)" 1
unlock; ok "it's gone" "$(soon asks 0)" 0; ok "and the bar knows where it is" "$(soon 'o location get' "Testby 60.17 24.94")" "Testby 60.17 24.94"; ok "and the home, read at the same time" "$(o location home)" "Hemma 61.5 25.5"
ok "nothing was given up" "$(gave_up)" 2

echo "== locked when a place is kept"
keepassxc --lock >/dev/null 2>&1; sleep 1
o location set Annan 1 2 >"$T/set" 2>&1 & SET=$!
ok "it asks" "$(soon asks 1 100)" 1; sleep 0.5; shot Virtual-1 keepassxc-locked; unlock; ok "it's gone" "$(soon asks 0)" 0; shot Virtual-1 keepassxc-kept; wait $SET; cat "$T/set"
ok "kept there, not in config.json" "$(grep -c '"location": "keyring"' "$CONFIG") $(grep -c Annan "$CONFIG")" "1 0"; ok "the new one" "$(o location get)" "Annan 1 2"

echo "== the bar's updated while it's locked"
runs() { [ "$(stat -Lc %i "/proc/$BAR/exe")" = "$(stat -c %i "$BIN")" ] && echo new || echo old; }
replace() { cp "$BIN" "$BIN.new"; mv "$BIN.new" "$BIN"; }
keepassxc --lock >/dev/null 2>&1; sleep 1; replace; ok "the new one runs" "$(soon runs new)" new; sleep 3; shot Virtual-1 keepassxc-updated
ok "nobody's asked" "$(asks)" 0; ok "it knows the place still" "$(o location get)" "Annan 1 2"
o capture toggle >/dev/null; sleep 2; ok "nor by the card that only wants to know if there's a stream address" "$(asks) $(pgrep -xc busctl)" "0 0"; key $ESC
ok "that isn't shown to other programs" "$(tr '\0' '\n' </proc/$BAR/environ | grep -c Annan) $(readlink /proc/$BAR/fd/0)" "0 /dev/null"

echo "== updated while the user's asked"
"$BIN" restart; ok "their own restart reads it anew" "$(soon asks 1 100)" 1; replace; sleep 4
ok "the update waits" "$(runs), $(asks)" "old, 1"; unlock; ok "until they've answered" "$(soon runs new)" new; sleep 3
ok "one window, and it's gone" "$(asks) $(pgrep -xc busctl)" "0 0"; ok "it knows the place" "$(o location get)" "Annan 1 2"

echo "== nobody answers"
keepassxc --lock >/dev/null 2>&1; sleep 1; "$BIN" restart; ok "it asks" "$(soon asks 1 100)" 1; sleep 1; pkill -x busctl; sleep 1; replace
ok "updated after that" "$(soon runs new)" new; sleep 3; ok "it doesn't ask again" "$(pgrep -xc busctl)" 0; unlock; ok "the window still answers" "$(soon asks 0)" 0

echo "== nobody answers, and it's unlocked later"
keepassxc --lock >/dev/null 2>&1; sleep 1; "$BIN" restart; ok "it asks" "$(soon asks 1 100)" 1; sleep 1; BEFORE=$(gave_up); rm -f "$T/fetched"; pkill -x busctl
ok "it gives up" "$(soon gave_up $((BEFORE + 2)) 150)" $((BEFORE + 2)); ok "the weather has no place" "$(told)" 0
unlock; ok "unlocked" "$(soon asks 0)" 0; ok "the weather is told, and no card was opened" "$(soon told 1)" 1; sleep 2
ok "nobody was asked again, nothing's read for ever" "$(asks) $(gave_up)" "0 $((BEFORE + 2))"
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
