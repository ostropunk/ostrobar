# bash tests/vm/phone.sh: the phone, with a stand-in for KDE Connect and the file chooser (fake_kde_connect.py), and made-up messages.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $PHONE_PID $FOCUS_RECORDER_PID 2>/dev/null; systemctl --user start xdg-desktop-portal; rm -rf "${TEST_DIR:?}"' EXIT
set_phone_state() { python3 - "$TEST_DIR/phone.json" "$@" <<'P'
import json, os, sys
state = {"paired": True, "reachable": True, "charge": 80, "charging": False, "refuses": False}
state.update(json.loads(sys.argv[2])); json.dump(state, open(sys.argv[1] + ".new", "w")); os.replace(sys.argv[1] + ".new", sys.argv[1])
P
}
request_count() { grep -cFx -- "$1" "$TEST_DIR/requests"; }
type_text() { timeout 5 wtype -- "$1"; sleep 0.3; }
mkdir "$TEST_DIR/bin" "$TEST_DIR/data"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; printf '#!/bin/sh\necho app >>"%s/requests"\n' "$TEST_DIR" >"$TEST_DIR/bin/kdeconnect-app"; chmod +x "$TEST_DIR"/bin/*
export PATH=$TEST_DIR/bin:$PATH XDG_DATA_HOME=$TEST_DIR/data; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/requests"; echo x >"$TEST_DIR/a picture.png"
mkdir -p "$TEST_DIR/data/kpeoplevcard/kdeconnect-ada"; printf 'BEGIN:VCARD\nFN:Ada Made-up\nTEL;CELL:070-123 45 67\nEND:VCARD\n' >"$TEST_DIR/data/kpeoplevcard/kdeconnect-ada/1.vcf"
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/giver" "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"
pkill -x kdeconnectd; systemctl --user stop xdg-desktop-portal; set_phone_state '{}'
python3 "$REPO/tests/vm/fake_kde_connect.py" "$TEST_DIR/phone.json" "$TEST_DIR/a picture.png" >>"$TEST_DIR/requests" 2>"$TEST_DIR/stand-in-errors" & PHONE_PID=$!
[ "$(wait_until 'request_count ready' 1)" = 1 ] || { cat "$TEST_DIR/stand-in-errors"; exit 1; }
write_config <<<'{ "bar": { "left": ["clock", "phone", "giver"] }, "hoverPeek": true, "extras": { "phone.send": true } }'
start_bar

echo "== the tab and the commands"
expect "'phone status' says the phone's name, that it's reachable, and its battery" "$(wait_until 'ostrobar phone status' "Ada's phone: reachable, 80%")" "Ada's phone: reachable, 80%"; screenshot Virtual-1 phone-tab
ostrobar phone ring >/dev/null; expect "'phone ring' makes the phone ring" "$(wait_until 'request_count ring' 1)" 1

echo "== its conversations"
PHONE_POINT="$(tab_center phone)"; record_focus; click $PHONE_POINT; sleep 2.5; screenshot Virtual-1 phone-card
expect "the newest first, with its name" "$(move_focus_to Ada | sed 's/, [0-9:]*$//')" "button: Ada Made-up, unread, Shall we meet at the library at six? I can bring the maps and the old notebook, if you bring the coffee., 1 attachment"
expect "and one by its number" "$(move_focus_to 0707 | sed 's/, [A-Z][a-z]* [0-9:]*$//')" "button: 0707654321, You: Thanks!"
move_focus_to Ada $UP >/dev/null; press_key $SPACE; sleep 1.2; screenshot Virtual-1 phone-thread
expect "the keyboard is in the answer's field" "$(focused | grep -c 'Reply')" 1; type_text "See you there"; press_key $ENTER
expect "Enter sends the answer" "$(wait_until "request_count 'sms 7 +46701234567 See you there'" 1)" 1; sleep 1.5; screenshot Virtual-1 phone-answered
type_text "half an ans"; press_key $ESC; sleep 0.4; expect "Esc: the list, and the card stays" "$(tab_value phone 'tab["open"]')" full
expect "where it was" "$(focused | cut -c1-19)" "button: Ada Made-up"; press_key $SPACE; sleep 1; screenshot Virtual-1 phone-draft; press_key $ENTER; expect "what was begun waited" "$(wait_until "request_count 'sms 7 +46701234567 half an ans'" 1)" 1

echo "== a new message, and one that isn't sent"
press_key $ESC; move_focus_to SMS $UP >/dev/null; press_key $RIGHT; press_key $SPACE; sleep 0.4; type_text "070 999 88 77"; press_key $TAB; type_text "Hello"; set_phone_state '{"refuses": true}'; press_key $ENTER
expect "a notification says that the message wasn't sent, and why" "$(wait_until 'wc -l <"$TEST_DIR/notifications"' 1) $(cut -d' ' -f6- "$TEST_DIR/notifications")" "1 The message wasn't sent To 070 999 88 77 (no SIM card). What you wrote is kept in the phone card."
set_phone_state '{}'; move_focus_to SMS $UP >/dev/null; press_key $RIGHT; press_key $SPACE; sleep 0.5; screenshot Virtual-1 phone-new; press_key $TAB; press_key $ENTER; expect "and back to be sent again" "$(wait_until "request_count 'sms 9 0709998877 Hello'" 1)" 1; press_key $ESC; press_key $ESC; move_cursor 900 600

echo "== files"
record_focus; click $PHONE_POINT; sleep 0.5; move_focus_to "button: Ring" $TAB >/dev/null; take_announcements >/dev/null; press_key $SPACE; sleep 0.5; expect "it rings, and that's said" "$(take_announcements)" "The phone is ringing"
move_focus_to "Send files" $TAB >/dev/null; press_key $SPACE; expect "a file that was chosen" "$(wait_until "request_count 'links file://$(sed 's/ /%20/g' <<<"$TEST_DIR/a picture.png")'" 1)" 1
last_notification() { cut -d' ' -f6- "$TEST_DIR/notifications" | tail -1; }; expect "and that's told" "$(wait_until last_notification "Sending to the phone a picture.png")" "Sending to the phone a picture.png"
set_phone_state '{"refuses": true}'; record_focus; click $PHONE_POINT; sleep 0.8; move_focus_to "Send files" $TAB >/dev/null; press_key $SPACE; expect "not sent: that's told too" "$(wait_until last_notification "The files weren't sent That didn't work. Open KDE Connect on the phone and try again.")" "The files weren't sent That didn't work. Open KDE Connect on the phone and try again."; set_phone_state '{}'

echo "== from other pills"
expect "it takes a place" "$(ostrobar giver targets geo)" "phone.send"; ostrobar giver send phone.send geo 'geo:59.3,18.1?q=59.3,18.1(Library)' >/dev/null; expect "for its map" "$(wait_until "request_count 'link geo:59.3,18.1?q=59.3,18.1(Library)'" 1)" 1
ostrobar giver send phone.send text/uri-list https://example.org/a >/dev/null; expect "a link from another pill is sent to the phone" "$(wait_until "request_count 'link https://example.org/a'" 1)" 1
expect "not any link" "$(ostrobar giver send phone.send text/uri-list tel:112 | cut -d' ' -f1)" None
ostrobar giver send phone.send notification Ring >/dev/null; expect "an alarm from another pill is sent to the phone" "$(wait_until "request_count 'ping Ring'" 1)" 1

ROUTE_GPX='<gpx><trk><type>bike</type><trkseg><trkpt lat="59.3" lon="18.1"/><trkpt lat="59.4" lon="18.2"/></trkseg></trk></gpx>'
ostrobar giver send phone.send application/gpx+xml "$ROUTE_GPX" >/dev/null; expect "a route, for Google Maps" "$(wait_until "request_count 'link https://www.google.com/maps/dir/?api=1&origin=59.300000%2C18.100000&destination=59.400000%2C18.200000&travelmode=bicycling'" 1)" 1
ostrobar giver send phone.send text/calendar "$(printf 'BEGIN:VEVENT\nUID:a\nDTSTART:20261204T073000Z\nSUMMARY:Dentist\nDESCRIPTION:secret\nEND:VEVENT' | tee "$TEST_DIR/sent-event")" >/dev/null
expect "an event from another pill is sent as a file" "$(wait_until 'grep -c "^links file:.*Dentist.ics" "$TEST_DIR/requests"' 1)" 1; EVENT_FILE=$(sed -n 's/^links file:\/\/\(.*Dentist.ics\)$/\1/p' "$TEST_DIR/requests"); expect "with its title" "$(grep -c SUMMARY:Dentist "$EVENT_FILE")" 1; expect_none "without its notes" secret "$TEST_DIR/sent-event" "$EVENT_FILE"

echo "== away"
set_phone_state '{"reachable": false}'; ostrobar phone status >/dev/null; expect "it isn't there" "$(wait_until 'ostrobar phone status' "Ada's phone: away")" "Ada's phone: away"; expect "nothing can be sent" "$(wait_until 'ostrobar giver targets geo' '')" ""
click $PHONE_POINT; sleep 0.7; screenshot Virtual-1 phone-searching; expect "it's searched for" "$(wait_until 'request_count search' 1)" 1; set_phone_state '{"charge": 12}'; sleep 4.5; screenshot Virtual-1 phone-low; expect "the phone that was away is found again, with its battery" "$(ostrobar phone status)" "Ada's phone: reachable, 12%"
press_key $ESC; set_phone_state '{"paired": false}'; ostrobar phone status >/dev/null; expect "when the phone is no longer paired, the status is 'no phone'" "$(wait_until 'ostrobar phone status' 'no phone')" "no phone"; move_cursor 900 600; click $PHONE_POINT; sleep 0.6; screenshot Virtual-1 phone-none
cat "$TEST_DIR/stand-in-errors"
echo "== its set-up"
set_phone_state '{"paired": false}'; printf '#!/bin/sh\nexit 0\n' >"$TEST_DIR/bin/kdeconnect-cli"; chmod +x "$TEST_DIR/bin/kdeconnect-cli"; export LANG=C.UTF-8
run_setup() { printf "$1" >"$TEST_DIR/answers"; timeout 90 python3 "$REPO/tests/vm/answer_questions.py" "$TEST_DIR/answers" "$REPO/target/release/ostrobar-setup" --pill phone | tr -d '\r' >"$TEST_DIR/set-up"; }
run_setup 'want to pair\t1\n'; expect "the set-up asks the phone to pair once, and shows the key and that it's paired" "$(request_count pair) $(grep -c 'key as here: A1B2\|^Paired\.' "$TEST_DIR/set-up")" "1 2"
expect "what it lets through" "$(grep -A9 'These are turned off' "$TEST_DIR/set-up" | grep '^  - ')" "  - SMS (SMS; Android permission: SMS)"
run_setup ''; expect "and then it's known" "$(request_count pair) $(grep -c "^The phone: Ada's phone (smartphone, connected)" "$TEST_DIR/set-up")" "1 1"

finish 'Gdk-WARNING .*Cannot get portal' 'phone: the phone: not connected'
