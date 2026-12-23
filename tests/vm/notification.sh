# bash tests/vm/notification.sh: the bell and its list, the popups, answers, do not disturb.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS $APP $OTHER 2>/dev/null; rm -rf "${T:?}"' EXIT
: >"$T/app.more"; : >"$T/app"
send() { for one in "$@"; do echo "$one" >>"$T/app.more"; done; sleep 0.6; }
did() { sleep 0.4; grep -v "^sent" "$T/app" | paste -sd';'; : >"$T/app"; }
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
# The position and size of each popup, as "x y width height"
pops() { timeout 5 hyprctl layers -j | python3 -c 'import json, sys
for screen in json.load(sys.stdin).values():
    for level in screen["levels"].values():
        for one in level:
            if one["namespace"].startswith("ostrobar-popups"): print(one["x"], one["y"], one["w"], one["h"])'; }
bell() { o bar pills | python3 -c 'import json, sys; one = next(p for p in json.load(sys.stdin) if p["pill"] == "notification"); print(round(one["x"] + one["width"] / 2))'; }
name() { o bar navTo notification >/dev/null; sleep 0.4; on; key $ESC; }
mkconf() { config <<<'{ "bar": { "left": ["workspaces"], "right": [{ "notification": { "popupSeconds": 2'"$1"' } }, "clock"] }, "hoverPeek": true, "extras": { "notification.dnd": true } }'; }
mkdir "$T/bin"; printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$T" >"$T/bin/xdg-open"; chmod +x "$T/bin/xdg-open"; export PATH=$T/bin:$PATH
mkconf; listen; begin; python3 "$REPO/tests/vm/noteapp.py" "$T/app.more" >>"$T/app" 2>"$T/app.err" & APP=$!
sleep 3; X=$(bell)

echo "== popups"
announced >/dev/null; send '{"title": "Anna", "body": "Lunch at <b>twelve</b>?", "picture": true}'; ok "one comes" "$(pops | wc -l)" 1; shot Virtual-1 note-popup
ok "it's said" "$(announced)" "Notification from App: Anna. Lunch at twelve?"
ok "it goes by itself" "$(sleep 2; soon 'pops | wc -l' 0) $(did)" "0 "
ok "and is in the bell" "$(name | grep -o 'Notifications, [0-9]*')" "Notifications, 1"
point 600 600; send '{"title": "Kept", "body": "Under the pointer"}'; read -r x y w h < <(pops); point $((x + 40)) $((y + 20)); sleep 2.5; ok "it stays under the pointer" "$(pops | wc -l)" 1; point 600 600; ok "and goes after" "$(sleep 2; soon 'pops | wc -l' 0)" 0
send '{"title": "One"}' '{"title": "Two"}' '{"title": "Three"}' '{"title": "Four"}' '{"title": "Five"}' '{"title": "Six", "hints": {"urgency": 2}, "body": "Critical"}'; shot Virtual-1 note-many
sleep 5; read -r x y w h < <(pops); ok "at most four; only the critical one stays" "$((h < 100))" 1; shot Virtual-1 note-critical
read -r x y w h < <(pops); click $((x + 60)) $((y + h / 2)) 0xC1; ok "a right click closes it" "$(soon 'pops | wc -l' 0) $(did)" "0 closed 8 2"
send '{"title": "Back", "replaces": 1, "body": "Changed"}'; ok "a changed one pops again" "$(pops | wc -l)" 1; ok "its number" "$(grep -c "sent 1$" "$T/app")" 1; did >/dev/null
read -r x y w h < <(pops); click $((x + 60)) $((y + h / 2)); ok "a click: done" "$(soon 'pops | wc -l' 0) $(did)" "0 closed 1 2"

echo "== how its text looks, and a link in it"
send '{"title": "Bold", "picture": true, "icon": "kitty", "body": "<a href=\"https://example.org/page\">A link first</a>, <b>bold</b>, <i>italic</i> and <u>underlined</u>, then enough words that it goes on over several lines and has to end somewhere, since a popup has no room for more than three lines of text whatever an app may think of that, or so one hopes when it is this long"}'; shot Virtual-1 note-rich
read -r x y w h < <(pops); ok "three lines" "$((h < 130))" 1; click $((x + 90)) $((y + 54)); ok "the link is what's opened" "$(cat "$T/opened")" "https://example.org/page"; ok "not the notification" "$(did)" ""
key $ESC; click $((x + w - 25)) $((y + 23)); ok "closed" "$(did)" "closed 9 2"; point 600 600

echo "== buttons and answers"
send '{"title": "Bo", "body": "Hi", "actions": ["default", "Show", "read", "Mark as read", "inline-reply", "Answer"], "hints": {"x-kde-reply-placeholder-text": "Say it"}}'; shot Virtual-1 note-reply
o notification reply >/dev/null; sleep 0.6; ok "the keyboard is in its field" "$(on)" "text: Say it"; shot Virtual-1 note-field
key 35 23 $ENTER; ok "sent" "$(did)" "replied 10 hi;closed 10 2"; ok "gone" "$(soon 'pops | wc -l' 0)" 0
send '{"title": "Bo", "body": "Again", "actions": ["default", "Show", "inline-reply", "Answer"]}'; point 600 600; o notification reply >/dev/null; sleep 0.6; key $ESC; sleep 2.6; ok "Esc: not answered, and it goes by itself" "$(pops | wc -l) $(did)" "0 "
o notification open; ok "opened: its app is told" "$(did)" "action 11 default;closed 11 2"

echo "== the list"
point $X 17; click $X 17; sleep 0.6; ok "open" "$(open)" '"open":"full"'; shot Virtual-1 note-list; announced >/dev/null
send '{"title": "Late", "body": "While it is open"}'; ok "a new one is said" "$(announced)" "Notification from App: Late. While it is open"; ok "no popup over the card" "$(pops | wc -l)" 0
send '{"close": 3}'; shot Virtual-1 note-still; ok "its app takes one back" "$(did)" "closed 3 3"
reach "Five" >/dev/null; echo "     the keyboard is on: $(on)"; key 111; ok "Delete closes it" "$(did)" "closed 7 2"; send '{"title": "Linked", "body": "See <a href=\"https://example.org/two\">this</a>"}'; reach "Linked" >/dev/null; key 24; ok "a link with the keyboard" "$(tail -1 "$T/opened")" "https://example.org/two"; send '{"close": 13}'; did >/dev/null
key $ESC; sleep 0.5; ok "closed: those waiting pop up" "$(soon 'pops | wc -l' 1)" 1
send '{"title": "Anna", "body": "Same", "app": "Phone"}' '{"title": "Mail: Anna", "body": "Same", "app": "Mail"}'; click $X 17; sleep 0.5; shot Virtual-1 note-also; key $ESC

echo "== do not disturb"
ok "from a command" "$(o notification setDnd true)" on; sleep 2.5; send '{"title": "Quiet"}'; ok "none pops up" "$(pops | wc -l)" 0
send '{"title": "Loud", "hints": {"urgency": 2}}'; ok "a critical one does" "$(pops | wc -l)" 1; shot Virtual-1 note-dnd; click $X 17 0xC2; ok "a middle click" "$(o notification dndState)" off
o share send do-not-disturb on >/dev/null; sleep 0.8; shot Virtual-1 note-asks; read -r x y w h < <(pops); click $((x + 70)) $((y + 81)); sleep 0.5; point 600 600; ok "from another, when the user says so" "$(o notification dndState)" on
end; begin; sleep 1; ok "it's kept over a restart" "$(o notification dndState)" on; o notification setDnd false >/dev/null
ok "and the notifications" "$(name | grep -o 'Notifications, [0-9]*')" "Notifications, 8"; click $X 17; sleep 0.5; shot Virtual-1 note-restart; key $ESC; point 600 600
o notification clear; ok "cleared" "$(name | grep -o 'Notifications, [0-9]*')" "Notifications, 0"

echo "== an app without answers of its own (Signal): pasted into its window"
cat >"$T/chat.py" <<'P'
import gi, sys
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk
def start(app):
    field = Gtk.Entry(); field.connect("activate", lambda f: (print("got", f.get_text(), flush=True), f.set_text("")))
    Gtk.ApplicationWindow(application=app, child=field).present()
app = Gtk.Application(application_id=sys.argv[1]); app.connect("activate", start); app.run()
P
active() { timeout 5 hyprctl activewindow -j | python3 -c 'import json, sys; print(json.load(sys.stdin).get("class"))'; }
python3 "$T/chat.py" org.test.signal >"$T/signal" 2>/dev/null & SIGNAL=$!; ok "its window" "$(soon active org.test.signal)" org.test.signal; timeout 3 wl-copy "as before" >/dev/null 2>&1
python3 "$T/chat.py" org.test.other >/dev/null 2>&1 & SECOND=$!; ok "another has the keyboard" "$(soon active org.test.other)" org.test.other
send '{"title": "Dora", "body": "Hi", "app": "Signal", "hints": {"desktop-entry": "signal"}, "actions": ["default", "Show"]}'; o notification reply >/dev/null; sleep 0.5; key 35 23 $ENTER
ok "it's there" "$(soon 'cat "$T/signal"' "got hi")" "got hi"; ok "the keyboard is back" "$(soon active org.test.other)" org.test.other; ok "and the clipboard" "$(soon 'timeout 3 wl-paste -n' "as before")" "as before"
send '{"title": "Eva", "actions": ["inline-reply", "Answer"]}'; o notification reply >/dev/null; sleep 0.5; ok "in the field" "$(on)" "text: Reply to Eva…"; shot Virtual-1 note-over; point 300 500; click 300 500; point 600 600; ok "a click elsewhere: not answered" "$(sleep 2; soon 'pops | wc -l' 0) $(timeout 5 hyprctl layers | grep -c ostrobar-around)" "0 0"
kill $SIGNAL $SECOND; did >/dev/null

echo "== beside a side bar"
config <<<'{ "barEdge": "left", "bar": { "left": ["notification"], "right": ["clock"] } }'; sleep 1.5; send '{"title": "Side"}'; pops | sed 's/^/     /'; shot Virtual-1 note-side; o notification clear

echo "== a place of its own, over all, and without a bell"
mkconf ', "streams": [{ "name": "chat", "apps": ["^chat"], "where": { "corner": "bottom-left", "x": 40, "y": 30 }, "overlay": true }]'; sleep 1.5
send '{"title": "There", "app": "Chatter"}' '{"title": "Here"}'; pops | sed 's/^/     /'; shot Virtual-1 note-streams; ok "two places" "$(pops | wc -l)" 2; sleep 3
config <<<'{ "bar": { "left": ["workspaces"], "right": ["clock"] }, "services": [{ "notification": { "popupSeconds": 3 } }] }'; sleep 2
send '{"title": "Corner"}'; ok "without a bell" "$(pops | wc -l)" 1; pops | sed 's/^/     /'; shot Virtual-1 note-corner

echo "== another program has them"
end; kill $APP; python3 "$REPO/tests/vm/noteapp.py" --server & OTHER=$!; sleep 1; mkconf; begin; click $X 17; sleep 0.6; shot Virtual-1 note-other; key $ESC; point 600 600
ok "the bell says so" "$(name | grep -o 'Another program shows your notifications')" "Another program shows your notifications"
kill $OTHER; sleep 1; ok "it ends: the bell has them" "$(name | grep -c 'gets no')" 0
grep -iE 'warn|error|panick|notif' "$LOG" | sort | uniq -c | cut -c1-190 | head; grep -v Warning "$T/app.err" | tail -3
echo "$BAD failed"
