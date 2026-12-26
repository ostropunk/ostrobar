# bash tests/vm/changes.sh: what is open or on its way when a pill, its entry or its tab goes away. With changer, a pill that does it when it's told to.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
at_end 'pkill -x kitty'
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/changer" "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"
# A bar that crashes is still there for a while, so it has to answer.
is_bar_running() { COMMAND_TIMEOUT=3 ostrobar bar pills | grep -q '"pill":"clock"' && echo yes || echo no; }
popup_layer_count() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-popups'; }
# What the window has got. Esc may come there too.
typed_letters() { tr -cd 'a-z' <"$TEST_DIR/typed"; }
last_message() { tail -1 "$MESSAGE_LOG"; }
# configure ENTRIES: writes a config with these entries to the left
configure() { write_config <<<"{ \"bar\": { \"left\": [$1], \"right\": [\"clock\"] } }"; sleep 1.5; }
CHANGER='{ "changer": { "name": "a" } }'
timeout 5 hyprctl dispatch 'hl.dsp.focus({ workspace = "1" })' >/dev/null
write_config <<<"{ \"bar\": { \"left\": [$CHANGER], \"right\": [\"clock\"] } }"; start_bar

echo "== the pill goes"
ostrobar changer preview >/dev/null; sleep 1; screenshot Virtual-1 changes-preview
configure ''; expect "the bar goes on when the pill that shows a theme's colours is taken away" "$(is_bar_running)" yes; screenshot Virtual-1 changes-preview-ended
[ "$(is_bar_running)" = yes ] || start_bar
configure "$CHANGER"

timeout 5 hyprctl eval 'hl.exec_cmd("kitty --title Typing sh -c \"stty -icanon; cat >'"$TEST_DIR"'/typed\"", { workspace = "1" })' >/dev/null; sleep 1.5
press_key 30; expect "the window gets what's typed" "$(typed_letters)" a
ostrobar changer field >/dev/null; expect_soon "a small card with a field opens" card_state '"open":"peek"'; sleep 0.5; press_key 48; expect "the field gets what's typed" "$(typed_letters)" a
press_key $ESC $ESC; sleep 0.3; ostrobar changer field >/dev/null; sleep 0.8; configure ''; press_key 46; expect "the pill goes: the window has the keyboard again" "$(typed_letters)" ac
pkill -x kitty; configure "$CHANGER"

echo "== the entry goes"
configure "$CHANGER, { \"changer\": { \"name\": \"b\" } }"
click $(ostrobar bar pills | python3 -c 'import json, sys
tab = [tab for tab in json.load(sys.stdin) if tab["pill"] == "changer"][1]; print(round(tab["x"] + tab["width"] / 2), round(tab["y"] + tab["height"] / 2))')
move_cursor 600 600; expect "its card is open" "$(last_message)" "opened changer 2"
: >"$MESSAGE_LOG"; configure "$CHANGER"; expect "the pill is told that the card is closed, before the entry is gone" "$(grep -v opened "$MESSAGE_LOG" | paste -sd';')" "closed changer 2;settings changer"

echo "== the tab goes"
ostrobar changer tabs >/dev/null; sleep 2.5   # from now on it has the tabs that are added and removed
move_cursor $(tab_center changer); expect_soon "a small card opens under the cursor" card_state '"open":"peek"'
ostrobar changer tabs >/dev/null & sleep 0.5; move_cursor 600 600; wait $!; sleep 3; expect "it closes when the cursor has left, though the tabs change meanwhile" "$(card_state)" ""

echo "== a tab comes before"
stop_bar; start_bar
open_tabs() { ostrobar bar pills | python3 -c 'import json, sys; print(*[tab["tab"] + ":" + tab["open"] for tab in json.load(sys.stdin) if tab["open"]])'; }
ostrobar changer tabField >/dev/null; expect_soon "a small card with a field opens" open_tabs last:peek
ostrobar changer tabBefore >/dev/null; expect_soon "a tab has come before it" "tab_value changer 'tab[\"tab\"]'" first; expect "the small card is still open" "$(open_tabs)" last:peek
sleep 0.5; press_key 30 $ENTER; expect "what is typed goes to its pill" "$(grep -c "^sent a$" "$MESSAGE_LOG")" 1; expect_soon "the same tab's card is pinned, not its neighbour's" open_tabs last:full
press_key $ESC

echo "== ⚠ goes"
stop_bar; start_bar
ostrobar changer problem >/dev/null; sleep 0.5; ostrobar bar focusPill configCheck >/dev/null; sleep 0.4; press_key $SPACE; sleep 0.6; screenshot Virtual-1 changes-problem
ostrobar changer popup >/dev/null; sleep 0.6; expect "a popup waits while the card is open" "$(popup_layer_count)" 0
ostrobar changer fine >/dev/null; expect_soon "the problem is solved, and the popup is shown" 'popup_layer_count' 1

echo "== the program goes"
stop_bar; start_bar
# Looked for all the time: when the pill can't start again, that also takes away what is left.
ostrobar changer vanish >/dev/null; expect "what a pill said just before it ended isn't shown" "$(for _ in $(seq 40); do popup_layer_count; sleep 0.1; done | sort -n | tail -1)" 0; expect "the bar goes on" "$(is_bar_running)" yes
finish 'changer'
