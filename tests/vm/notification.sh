# bash tests/vm/notification.sh: the bell and its list, the popups, answers, do not disturb.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
: >"$TEST_DIR/app.input"; : >"$TEST_DIR/app"
send_notifications() { for notification in "$@"; do echo "$notification" >>"$TEST_DIR/app.input"; done; sleep 0.6; }
take_app_events() { sleep 0.4; grep -v "^sent" "$TEST_DIR/app" | paste -sd';'; : >"$TEST_DIR/app"; }
# The position and size of each popup, as "x y width height"
popup_boxes() { timeout 5 hyprctl layers -j | python3 -c 'import json, sys
for screen in json.load(sys.stdin).values():
    for level in screen["levels"].values():
        for layer in level:
            if layer["namespace"].startswith("ostrobar-popups"): print(layer["x"], layer["y"], layer["w"], layer["h"])'; }
configure_notifications() { write_config <<<'{ "bar": { "left": ["workspaces"], "right": [{ "notification": { "popupSeconds": 2'"$1"' } }, "clock"] }, "hoverPeek": true, "extras": { "notification.doNotDisturb": true } }'; }
mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$TEST_DIR" >"$TEST_DIR/bin/xdg-open"; chmod +x "$TEST_DIR/bin/xdg-open"; export PATH=$TEST_DIR/bin:$PATH
configure_notifications; record_focus; start_bar; python3 "$REPO/tests/vm/notification_app.py" "$TEST_DIR/app.input" >>"$TEST_DIR/app" 2>"$TEST_DIR/app.err" & NOTIFIER_PID=$!
sleep 3; BELL_X=$(tab_center_x notification)

echo "== popups"
take_announcements >/dev/null; send_notifications '{"title": "Anna", "body": "Lunch at <b>twelve</b>?", "picture": true}'; expect "a new notification pops up" "$(popup_boxes | wc -l)" 1; screenshot Virtual-1 note-popup
expect "a screen reader is told the new notification, without its markup" "$(take_announcements)" "Notification from App: Anna. Lunch at twelve?"
expect "it goes by itself" "$(sleep 2; wait_until 'popup_boxes | wc -l' 0) $(take_app_events)" "0 "
expect "and is in the bell" "$(tab_text notification 0.4 | grep -o 'Notifications, [0-9]*')" "Notifications, 1"
move_cursor 600 600; send_notifications '{"title": "Kept", "body": "Under the pointer"}'; read -r x y width height < <(popup_boxes); TWO_LINES_HEIGHT=$height; move_cursor $((x + 40)) $((y + 20)); sleep 2.5; expect "it stays under the pointer" "$(popup_boxes | wc -l)" 1; move_cursor 600 600; expect "and goes after" "$(sleep 2; wait_until 'popup_boxes | wc -l' 0)" 0
popups_height() { local x y width height; read -r x y width height < <(popup_boxes); echo "${height:-0}"; }
send_notifications '{"title": "One"}' '{"title": "Two"}' '{"title": "Three"}' '{"title": "Four"}'; height_of_four=$(popups_height); send_notifications '{"title": "Five"}'
height_of_five=$(popups_height); expect "at most four popups are shown: a fifth waits behind a button" "$((height_of_four > 2 * TWO_LINES_HEIGHT && height_of_five < height_of_four + 40)) $(is_on_screen '1 more notification')" "1 yes"
send_notifications '{"title": "Six", "hints": {"urgency": 2}, "body": "Critical"}'; screenshot Virtual-1 note-many
sleep 5; read -r x y width height < <(popup_boxes); expect "after five seconds only the critical popup is left" "$((height < 100))" 1; screenshot Virtual-1 note-critical
read -r x y width height < <(popup_boxes); click $((x + 60)) $((y + height / 2)) 0xC1; expect "a right click closes it" "$(wait_until 'popup_boxes | wc -l' 0) $(take_app_events)" "0 closed 8 2"
send_notifications '{"title": "Back", "replaces": 1, "body": "Changed"}'; expect "a changed one pops again" "$(popup_boxes | wc -l)" 1; expect "the changed notification keeps its number" "$(grep -c "sent 1$" "$TEST_DIR/app")" 1; take_app_events >/dev/null
read -r x y width height < <(popup_boxes); click $((x + 60)) $((y + height / 2)); expect "a click: done" "$(wait_until 'popup_boxes | wc -l' 0) $(take_app_events)" "0 closed 1 2"

echo "== how its text looks, and a link in it"
send_notifications '{"title": "Bold", "picture": true, "icon": "kitty", "body": "<a href=\"https://example.org/page\">A link first</a>, <b>bold</b>, <i>italic</i> and <u>underlined</u>, then enough words that it goes on over several lines and has to end somewhere, since a popup has no room for more than three lines of text whatever an app may think of that, or so one hopes when it is this long"}'; screenshot Virtual-1 note-rich
read -r x y width height < <(popup_boxes); expect "a long text has three lines in the popup, and is cut there" "$((height >= TWO_LINES_HEIGHT + 20 && height < 130))" 1; click $((x + 90)) $((y + 54)); expect "the link is what's opened" "$(cat "$TEST_DIR/opened")" "https://example.org/page"; expect "not the notification" "$(take_app_events)" ""
press_key $ESC; click $((x + width - 25)) $((y + 23)); expect "the × on the popup closes it, and its app is told" "$(take_app_events)" "closed 9 2"; move_cursor 600 600

echo "== buttons and answers"
send_notifications '{"title": "Bo", "body": "Hi", "actions": ["default", "Show", "read", "Mark as read", "inline-reply", "Answer"], "hints": {"x-kde-reply-placeholder-text": "Say it"}}'; screenshot Virtual-1 note-reply
ostrobar notification replyToNewest >/dev/null; sleep 0.6; expect "the keyboard is in its field" "$(focused)" "text: Say it"; screenshot Virtual-1 note-field
press_key 35 23 $ENTER; expect "Enter sends the reply to the app, and the notification is closed" "$(take_app_events)" "replied 10 hi;closed 10 2"; expect "the popup goes when the reply has been sent" "$(wait_until 'popup_boxes | wc -l' 0)" 0
send_notifications '{"title": "Bo", "body": "Again", "actions": ["default", "Show", "inline-reply", "Answer"]}'; move_cursor 600 600; ostrobar notification replyToNewest >/dev/null; sleep 0.6; press_key $ESC; sleep 2.6; expect "Esc: not answered, and it goes by itself" "$(popup_boxes | wc -l) $(take_app_events)" "0 "
ostrobar notification openNewest; expect "opened: its app is told" "$(take_app_events)" "action 11 default;closed 11 2"

echo "== the list"
move_cursor $BELL_X 17; click $BELL_X 17; sleep 0.6; expect "a click on the bell opens the list" "$(card_state)" '"open":"full"'; screenshot Virtual-1 note-list; take_announcements >/dev/null
send_notifications '{"title": "Late", "body": "While it is open"}'; expect "a new one is said" "$(take_announcements)" "Notification from App: Late. While it is open"; expect "no popup over the card" "$(popup_boxes | wc -l)" 0
send_notifications '{"close": 3}'; screenshot Virtual-1 note-still; expect "its app takes one back" "$(take_app_events)" "closed 3 3"
move_focus_to "Five" >/dev/null; echo "     the keyboard is on: $(focused)"; press_key 111; expect "Delete closes it" "$(take_app_events)" "closed 7 2"; send_notifications '{"title": "Linked", "body": "See <a href=\"https://example.org/two\">this</a>"}'; move_focus_to "Linked" >/dev/null; press_key 24; expect "a link with the keyboard" "$(tail -1 "$TEST_DIR/opened")" "https://example.org/two"; send_notifications '{"close": 13}'; take_app_events >/dev/null
press_key $ESC; sleep 0.5; expect "closed: those waiting pop up" "$(wait_until 'popup_boxes | wc -l' 1)" 1
send_notifications '{"title": "Anna", "body": "Same", "app": "Phone"}' '{"title": "Mail: Anna", "body": "Same", "app": "Mail"}'; click $BELL_X 17; sleep 0.5; screenshot Virtual-1 note-also; press_key $ESC

echo "== do not disturb"
expect "from a command" "$(ostrobar notification setDoNotDisturb true)" on; sleep 2.5; send_notifications '{"title": "Quiet"}'; expect "none pops up" "$(popup_boxes | wc -l)" 0
send_notifications '{"title": "Loud", "hints": {"urgency": 2}}'; expect "a critical one does" "$(popup_boxes | wc -l)" 1; screenshot Virtual-1 note-dnd; click $BELL_X 17 0xC2; expect "a middle click" "$(ostrobar notification doNotDisturbState)" off
ostrobar share send do-not-disturb on >/dev/null; sleep 0.8; screenshot Virtual-1 note-asks; read -r x y width height < <(popup_boxes); click $((x + 70)) $((y + 81)); sleep 0.5; move_cursor 600 600; expect "from another, when the user says so" "$(ostrobar notification doNotDisturbState)" on
stop_bar; start_bar; sleep 1; expect "it's kept over a restart" "$(ostrobar notification doNotDisturbState)" on; ostrobar notification setDoNotDisturb false >/dev/null
expect "and the notifications" "$(tab_text notification 0.4 | grep -o 'Notifications, [0-9]*')" "Notifications, 8"; click $BELL_X 17; sleep 0.5; screenshot Virtual-1 note-restart; press_key $ESC; move_cursor 600 600
ostrobar notification clear; expect "'notification clear' empties the list" "$(tab_text notification 0.4 | grep -o 'Notifications, [0-9]*')" "Notifications, 0"

echo "== an app without answers of its own (Signal): pasted into its window"
cat >"$TEST_DIR/chat.py" <<'P'
import gi, sys
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk
def start(app):
    field = Gtk.Entry(); field.connect("activate", lambda entry: (print("got", entry.get_text(), flush=True), entry.set_text("")))
    Gtk.ApplicationWindow(application=app, child=field).present()
app = Gtk.Application(application_id=sys.argv[1]); app.connect("activate", start); app.run()
P
active_window_class() { timeout 5 hyprctl activewindow -j | python3 -c 'import json, sys; print(json.load(sys.stdin).get("class"))'; }
python3 "$TEST_DIR/chat.py" org.test.signal >"$TEST_DIR/signal" 2>/dev/null & SIGNAL_PID=$!; expect "the chat app's window is there, with the focus" "$(wait_until active_window_class org.test.signal)" org.test.signal; timeout 3 wl-copy "as before" >/dev/null 2>&1
python3 "$TEST_DIR/chat.py" org.test.other >/dev/null 2>&1 & OTHER_APP_PID=$!; expect "another has the keyboard" "$(wait_until active_window_class org.test.other)" org.test.other
send_notifications '{"title": "Dora", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal"}, "actions": ["default", "Show"]}'; ostrobar notification replyToNewest >/dev/null; sleep 0.5; press_key 35 23 $ENTER
expect "the reply is pasted and sent in the chat app" "$(wait_until 'cat "$TEST_DIR/signal"' "got hi")" "got hi"; expect "the keyboard is back" "$(wait_until active_window_class org.test.other)" org.test.other; expect "and the clipboard" "$(wait_until 'timeout 3 wl-paste -n' "as before")" "as before"
send_notifications '{"title": "Eva", "actions": ["inline-reply", "Answer"]}'; ostrobar notification replyToNewest >/dev/null; sleep 0.5; expect "in the field" "$(focused)" "text: Reply to Eva…"; click_catcher_count() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-around'; }; expect "clicks elsewhere are caught meanwhile" "$(click_catcher_count)" 1; screenshot Virtual-1 note-over; move_cursor 300 500; click 300 500; move_cursor 600 600; expect "a click elsewhere: not answered" "$(sleep 2; wait_until 'popup_boxes | wc -l' 0) $(click_catcher_count)" "0 0"
send_notifications '{"title": "Eva", "actions": ["inline-reply", "Answer"]}'; ostrobar notification replyToNewest >/dev/null; sleep 0.5; pkill -STOP -x ostrobar-notifi; press_key $ESC; expect "Esc gives the keyboard back, also when the pill doesn't answer" "$(click_catcher_count)" 0; ostrobar bar focusPill notification >/dev/null; press_key $SPACE; sleep 0.4; press_key $ESC $ESC; sleep 0.4; expect "and it isn't taken again when a card has been open meanwhile" "$(click_catcher_count)" 0; pkill -CONT -x ostrobar-notifi; sleep 2.6
kill $SIGNAL_PID $OTHER_APP_PID; take_app_events >/dev/null

echo "== beside a side bar"
write_config <<<'{ "barEdge": "left", "bar": { "left": ["notification"], "right": ["clock"] } }'; sleep 1.5; send_notifications '{"title": "Side"}'; popup_boxes | sed 's/^/     /'; read -r x y width height < <(popup_boxes); BAR_WIDTH=$(side_bar_width)
# It begins where the tab's box ends, and the bar takes a few pixels more than its boxes.
expect "the popup is beside the bar, not under it" "$((BAR_WIDTH > 0 && ${x:-0} > BAR_WIDTH - 8 && ${x:-0} < BAR_WIDTH + 100))" 1; screenshot Virtual-1 note-side; ostrobar notification clear

echo "== a place of its own, over all, and without a bell"
configure_notifications ', "popupGroups": [{ "name": "chat", "apps": ["^chat"], "where": { "corner": "bottom-left", "x": 40, "y": 30 }, "aboveFullscreen": true }]'; sleep 1.5
send_notifications '{"title": "There", "app": "Chatter"}' '{"title": "Here"}'; popup_boxes | sed 's/^/     /'; screenshot Virtual-1 note-streams; expect "popups of two groups are shown in two places" "$(popup_boxes | wc -l)" 2; sleep 3
write_config <<<'{ "bar": { "left": ["workspaces"], "right": ["clock"] }, "services": [{ "notification": { "popupSeconds": 3 } }] }'; sleep 2
send_notifications '{"title": "Corner"}'; expect "without a bell" "$(popup_boxes | wc -l)" 1; popup_boxes | sed 's/^/     /'; screenshot Virtual-1 note-corner

echo "== what others see when something is hidden"
is_area_black() { grim -g "$1" - | magick - -format '%[fx:maxima < 0.02 ? 1 : 0]' info:; }
# popup_visibility CAPTURES: what a capture shows of the bar and of a new mail's popup, while captures are set like this
popup_visibility() {
    local x y width height
    write_config <<<"{ \"bar\": { \"left\": [\"workspaces\"], \"right\": [{ \"notification\": { \"popupSeconds\": 4 } }, \"clock\"] }, \"captures\": $1 }"; sleep 1.5
    # Each has a text of its own, because the same news is only shown once.
    send_notifications "{\"title\": \"Ada Made-up\", \"body\": \"Subject $EPOCHREALTIME\"}"; read -r x y width height < <(popup_boxes)
    echo "bar $(is_area_black "2,2 200x26" | sed 's/0/shown/; s/1/hidden/'), popup $(is_area_black "$x,$y ${width}x$height" | sed 's/0/shown/; s/1/hidden/')"; wait_until 'popup_boxes | wc -l' 0 30 >/dev/null
}
expect "nothing is hidden by itself" "$(popup_visibility '{}')" "bar shown, popup shown"
expect "Mail is hidden, a mail comes: its popup isn't seen" "$(popup_visibility '{"pills": {"mail": "leftOut"}}')" "bar hidden, popup hidden"
expect "the popup is hidden by its own rule, and not only under the bar's" "$(popup_visibility '{"bar": "shown", "apps": {"org.example.Mail": "leftOut"}}')" "bar shown, popup hidden"
expect "the user can have the popups shown" "$(popup_visibility '{"bar": "shown", "popups": "shown", "apps": {"org.example.Mail": "leftOut"}}')" "bar shown, popup shown"
configure_notifications; sleep 1

echo "== cards that are opened and closed meanwhile"
# Two seconds in all, and not two seconds from the last time that a card was closed
send_notifications '{"title": "Between cards"}'; expect "the popup is there first" "$(popup_boxes | wc -l)" 1; for _ in 1 2 3 4 5; do click $(tab_center clock); press_key $ESC; sleep 0.5; done; expect "its time goes on when cards are opened and closed meanwhile" "$(popup_boxes | wc -l) $(card_state)" "0 "; move_cursor 600 600; sleep 1
send_notifications '{"title": "Read slowly"}'; read -r x y width height < <(popup_boxes); move_cursor $((x + 40)) $((y + 20)); ostrobar bar focusPill clock >/dev/null; press_key $ENTER; expect "the popup makes room for a card that is opened with the keyboard" "$(popup_boxes | wc -l) $(card_state)" '0 "open":"full"'
press_key $ESC $ESC; sleep 3; expect "afterwards it stays under the pointer" "$(popup_boxes | wc -l)" 1; move_cursor 600 600; expect "and goes when the pointer has left" "$(sleep 2; wait_until 'popup_boxes | wc -l' 0)" 0

echo "== another program has them"
stop_bar; kill $NOTIFIER_PID; python3 "$REPO/tests/vm/notification_app.py" --server & OTHER_SERVER_PID=$!; sleep 1; configure_notifications; start_bar; click $BELL_X 17; sleep 0.6; screenshot Virtual-1 note-other; press_key $ESC; move_cursor 600 600
expect "the bell says so" "$(tab_text notification 0.4 | grep -o 'Another program shows your notifications')" "Another program shows your notifications"
kill $OTHER_SERVER_PID; expect "when the other program ends, the bell has them again" "$(wait_until 'tab_text notification 0.4 | grep -cE "^button: Notifications, [0-9]+$"' 1 20)" 1
grep -v Warning "$TEST_DIR/app.err" | tail -3
finish
