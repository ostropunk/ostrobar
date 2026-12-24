# bash tests/vm/phone.sh: the phone, with a stand-in for KDE Connect and the file chooser (connect.py), and made-up messages.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $PHONE $LISTENS 2>/dev/null; systemctl --user start xdg-desktop-portal; rm -rf "${T:?}"' EXIT
soon() { for _ in $(seq "${3:-60}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
there() { o bar pills | python3 -c "import json, sys; t = next(p for p in json.load(sys.stdin) if p['pill'] == 'phone'); print($1)"; }
is() { python3 - "$T/phone.json" "$@" <<'P'
import json, os, sys
now = {"paired": True, "reachable": True, "charge": 80, "charging": False, "refuses": False}
now.update(json.loads(sys.argv[2])); json.dump(now, open(sys.argv[1] + ".new", "w")); os.replace(sys.argv[1] + ".new", sys.argv[1])
P
}
asked() { grep -cFx -- "$1" "$T/asked"; }
write() { timeout 5 wtype -- "$1"; sleep 0.3; }
mkdir "$T/bin" "$T/data"; printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"; printf '#!/bin/sh\necho app >>"%s/asked"\n' "$T" >"$T/bin/kdeconnect-app"; chmod +x "$T"/bin/*
export PATH=$T/bin:$PATH XDG_DATA_HOME=$T/data; : >"$T/said"; : >"$T/asked"; echo x >"$T/a picture.png"
mkdir -p "$T/data/kpeoplevcard/kdeconnect-ada"; printf 'BEGIN:VCARD\nFN:Ada Made-up\nTEL;CELL:070-123 45 67\nEND:VCARD\n' >"$T/data/kpeoplevcard/kdeconnect-ada/1.vcf"
mkdir -p "$T/config/ostrobar/pills"; cp -r "$REPO/tests/vm/giver" "$T/config/ostrobar/pills/"; export HEARD=$T/heard; : >"$HEARD"
pkill -x kdeconnectd; systemctl --user stop xdg-desktop-portal; is '{}'
python3 "$REPO/tests/vm/connect.py" "$T/phone.json" "$T/a picture.png" >>"$T/asked" 2>"$T/wrong" & PHONE=$!
[ "$(soon 'asked ready' 1)" = 1 ] || { cat "$T/wrong"; exit 1; }
config <<<'{ "bar": { "left": ["clock", "phone", "giver"] }, "hoverPeek": true, "extras": { "phone.send": true } }'
begin

echo "== the tab and the commands"
ok "its state" "$(soon 'o phone status' "Ada's phone: reachable, 80%")" "Ada's phone: reachable, 80%"; shot Virtual-1 phone-tab
o phone ring >/dev/null; ok "it rings" "$(soon 'asked ring' 1)" 1

echo "== its conversations"
AT="$(there 'round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2)')"; listen; click $AT; sleep 2.5; shot Virtual-1 phone-card
ok "the newest first, with its name" "$(reach Ada | sed 's/, [0-9:]*$//')" "button: Ada Made-up, unread, Shall we meet at the library at six? I can bring the maps and the old notebook, if you bring the coffee., 1 attachment"
ok "and one by its number" "$(reach 0707 | sed 's/, [A-Z][a-z]* [0-9:]*$//')" "button: 0707654321, You: Thanks!"
reach Ada $UP >/dev/null; key $SPACE; sleep 1.2; shot Virtual-1 phone-thread
ok "the keyboard is in the answer's field" "$(on | grep -c 'Reply')" 1; write "See you there"; key $ENTER
ok "it's sent" "$(soon "asked 'sms 7 +46701234567 See you there'" 1)" 1; sleep 1.5; shot Virtual-1 phone-answered
write "half an ans"; key $ESC; sleep 0.4; ok "Esc: the list, and the card stays" "$(there 't["open"]')" full
ok "where it was" "$(on | cut -c1-19)" "button: Ada Made-up"; key $SPACE; sleep 1; shot Virtual-1 phone-draft; key $ENTER; ok "what was begun waited" "$(soon "asked 'sms 7 +46701234567 half an ans'" 1)" 1

echo "== a new message, and one that isn't sent"
key $ESC; reach SMS $UP >/dev/null; key $RIGHT; key $SPACE; sleep 0.4; write "070 999 88 77"; key $TAB; write "Hello"; is '{"refuses": true}'; key $ENTER
ok "it's told" "$(soon 'wc -l <"$T/said"' 1) $(cut -d' ' -f6- "$T/said")" "1 The message wasn't sent To 070 999 88 77 (no SIM card). What you wrote is kept in the phone card."
is '{}'; reach SMS $UP >/dev/null; key $RIGHT; key $SPACE; sleep 0.5; shot Virtual-1 phone-new; key $TAB; key $ENTER; ok "and back to be sent again" "$(soon "asked 'sms 9 0709998877 Hello'" 1)" 1; key $ESC; key $ESC; point 900 600

echo "== files"
listen; click $AT; sleep 0.5; reach "button: Ring" $TAB >/dev/null; announced >/dev/null; key $SPACE; sleep 0.5; ok "it rings, and that's said" "$(announced)" "The phone is ringing"
reach "Send files" $TAB >/dev/null; key $SPACE; ok "a file that was chosen" "$(soon "asked 'links file://$(sed 's/ /%20/g' <<<"$T/a picture.png")'" 1)" 1
told() { cut -d' ' -f6- "$T/said" | tail -1; }; ok "and that's told" "$(soon told "Sending to the phone a picture.png")" "Sending to the phone a picture.png"
is '{"refuses": true}'; listen; click $AT; sleep 0.8; reach "Send files" $TAB >/dev/null; key $SPACE; ok "not sent: that's told too" "$(soon told "The files weren't sent That didn't work. Open KDE Connect on the phone and try again.")" "The files weren't sent That didn't work. Open KDE Connect on the phone and try again."; is '{}'

echo "== from other pills"
ok "it takes a place" "$(o giver targets geo)" "phone.send"; o giver send phone.send geo 'geo:59.3,18.1?q=59.3,18.1(Library)' >/dev/null; ok "for its map" "$(soon "asked 'link geo:59.3,18.1?q=59.3,18.1(Library)'" 1)" 1
o giver send phone.send text/uri-list https://example.org/a >/dev/null; ok "a link" "$(soon "asked 'link https://example.org/a'" 1)" 1
ok "not any link" "$(o giver send phone.send text/uri-list tel:112 | cut -d' ' -f1)" None
o giver send phone.send notification Ring >/dev/null; ok "an alarm" "$(soon "asked 'ping Ring'" 1)" 1

GPX='<gpx><trk><type>bike</type><trkseg><trkpt lat="59.3" lon="18.1"/><trkpt lat="59.4" lon="18.2"/></trkseg></trk></gpx>'
o giver send phone.send application/gpx+xml "$GPX" >/dev/null; ok "a route, for Google Maps" "$(soon "asked 'link https://www.google.com/maps/dir/?api=1&origin=59.300000%2C18.100000&destination=59.400000%2C18.200000&travelmode=bicycling'" 1)" 1
o giver send phone.send text/calendar "$(printf 'BEGIN:VEVENT\nUID:a\nDTSTART:20261204T073000Z\nSUMMARY:Dentist\nDESCRIPTION:secret\nEND:VEVENT')" >/dev/null
ok "an event" "$(soon 'grep -c "^links file:.*Dentist.ics" "$T/asked"' 1)" 1; ICS=$(sed -n 's/^links file:\/\/\(.*Dentist.ics\)$/\1/p' "$T/asked"); ok "without its notes" "$(grep -c SUMMARY:Dentist "$ICS") $(grep -c secret "$ICS")" "1 0"

echo "== away"
is '{"reachable": false}'; o phone status >/dev/null; ok "it isn't there" "$(soon 'o phone status' "Ada's phone: away")" "Ada's phone: away"; ok "nothing can be sent" "$(soon 'o giver targets geo' '')" ""
click $AT; sleep 0.7; shot Virtual-1 phone-searching; ok "it's searched for" "$(soon 'asked search' 1)" 1; is '{"charge": 12}'; sleep 4.5; shot Virtual-1 phone-low; ok "and found" "$(o phone status)" "Ada's phone: reachable, 12%"
key $ESC; is '{"paired": false}'; o phone status >/dev/null; ok "none" "$(soon 'o phone status' 'no phone')" "no phone"; point 900 600; click $AT; sleep 0.6; shot Virtual-1 phone-none
grep -iE 'warn|error|panick|not shown' "$LOG" | sort | uniq -c | cut -c1-170 | head; cat "$T/wrong"
echo "== its set-up"
is '{"paired": false}'; printf '#!/bin/sh\nexit 0\n' >"$T/bin/kdeconnect-cli"; chmod +x "$T/bin/kdeconnect-cli"; export LANG=C.UTF-8
set_up() { printf "$1" >"$T/answers"; timeout 90 python3 "$REPO/tests/vm/answers.py" "$T/answers" "$REPO/target/release/ostrobar-setup" --pill phone | tr -d '\r' >"$T/set-up"; }
set_up 'want to pair\t1\n'; ok "paired" "$(asked pair) $(grep -c 'key as here: A1B2\|^Paired\.' "$T/set-up")" "1 2"
ok "what it lets through" "$(grep -A9 'These are turned off' "$T/set-up" | grep '^  - ')" "  - SMS (SMS; Android permission: SMS)"
set_up ''; ok "and then it's known" "$(asked pair) $(grep -c "^The phone: Ada's phone (smartphone, connected)" "$T/set-up")" "1 1"

echo "$BAD failed"
