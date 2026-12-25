# bash tests/vm/share.sh: commands from outside, and pills that send things to each other and ask each other.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{giver,taker} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"
extras_setting='"extras": { "taker.good": true, "taker.silent": true, "taker.dies": true, "taker.show": true, "taker.note": true, "taker.off": false }'
write_config <<<"{ \"theme\": \"gruvbox/dark\", \"bar\": { \"left\": [\"example\", \"giver\", \"taker\", \"nopill\"] }, $extras_setting }"
expect_messages() { expect "$1" "$(paste -sd';' "$MESSAGE_LOG")" "$2"; : >"$MESSAGE_LOG"; }
"$BIN" bar toggleKeyboard >/dev/null 2>&1; expect "no bar: it says so, and fails" "$? $(ostrobar theme get)" "1 ostrobar: the bar isn't running"
# A stand-in for notify-send. It writes down what it is told, and gives an answer once there is one.
mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >"%s/question"; rm -f "%s/chosen-button"\nwhile [ ! -s "%s/chosen-button" ]; do sleep 0.1; done; cat "%s/chosen-button"\n' "$TEST_DIR" "$TEST_DIR" "$TEST_DIR" "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; export PATH=$TEST_DIR/bin:$PATH
start_bar; move_cursor 600 600

echo "== commands"
expect "'theme get' prints the theme in the config" "$(ostrobar theme get)" gruvbox/dark; expect "another for now" "$(ostrobar theme set nord)" nord/dark; expect "'theme light' gives the light variant of the same theme" "$(ostrobar theme set gruvbox; ostrobar theme light)" "$(printf 'gruvbox/dark\ngruvbox/light')"; screenshot Virtual-1 light
expect "'theme toggle' goes back to the dark variant" "$(ostrobar theme toggle)" gruvbox/dark; ostrobar theme set nope >/dev/null; expect "one there isn't: not 0" "$?" 1
expect "'lang set sv' changes the language" "$(ostrobar lang set sv) $(ostrobar lang get)" "sv sv"; expect "what's wrong, in it" "$(ostrobar config problems | grep -c 'finns inte. Kontrollera stavningen')" 1
ostrobar theme set nord >/dev/null; stop_bar; start_bar; expect "kept over a restart" "$(ostrobar theme get) $(ostrobar lang get)" "nord/dark sv"
write_config <<<"{ \"theme\": \"dracula/dark\", \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, $extras_setting }"; sleep 1.6; expect "until the config has another" "$(ostrobar theme get) $(ostrobar lang get)" "dracula/dark sv"; ostrobar lang set en >/dev/null
expect "a pill's own" "$(ostrobar example count)" 0; move_cursor 600 600; click 30 17; expect "after a click" "$(ostrobar example count) $(ostrobar example reset)" "1 0"
ostrobar giver fail >/dev/null; expect "one that fails: not 0" "$?" 1; expect "with its words" "$(ostrobar giver fail)" "ostrobar: failed"
expect "where the pills are" "$(ostrobar bar pills | python3 -c 'import json, sys; print([(tab["pill"], tab["edge"], tab["open"]) for tab in json.load(sys.stdin)])')" "[('example', 'top', None), ('giver', 'top', None), ('taker', 'top', None)]"
expect "what there is for one" "$(ostrobar example | paste -sd,)" "example count,example reset"; expect "'ostrobar commands' lists all 50 commands" "$(ostrobar commands | grep -c .)" 50; ostrobar fly away >/dev/null; expect "one there isn't" "$?" 1
asked_at=$(date +%s); ostrobar taker never; ended_at=$(date +%s); expect "one that's never answered ends" "$((ended_at - asked_at >= 9 && ended_at - asked_at < 13))" 1
expect "one that dies with it" "$(ostrobar taker die)" "ostrobar: it stopped"; sleep 2.5
ostrobar giver open >/dev/null; sleep 0.5; expect "a pill opens its own card" "$(ostrobar bar pills | grep -o '"open":"full"')" '"open":"full"'; screenshot Virtual-1 own; ostrobar giver close >/dev/null; sleep 0.4; expect "and closes it" "$(ostrobar bar pills | grep -c '"open":"full"')" 0
ostrobar bar focusPill taker; sleep 0.4; screenshot Virtual-1 onto; ydotool key 1:1 1:0; sleep 0.3

echo "== sending"
expect "who takes it: those that are on, and its own" "$(ostrobar giver targets text/plain)" "taker.dies,taker.good,taker.silent"
receipt=$(ostrobar giver send taker.good text/plain hello); expect "what one pill sends is received by the other, which says that it's kept" "${receipt#* }" kept; expect_messages "the receiver got the type, the text and the sender" "taker.good from giver: text/plain hello  key=None"
expect "the same thing has the same id" "$(ostrobar giver send taker.good text/plain hello)" "$receipt"; expect "the last one used comes first" "$(ostrobar giver targets text/plain)" "taker.good,taker.dies,taker.silent"
expect "not taken, and why" "$(ostrobar giver send taker.good text/plain bad)" "None not that one"; expect "sending to a receiver that's turned off is refused" "$(ostrobar giver send taker.off text/plain x)" "None there's nobody who takes it"; : >"$MESSAGE_LOG"
ostrobar giver withdraw taker.good "${receipt% *}" >/dev/null; ostrobar giver withdraw taker.good other:1 >/dev/null; sleep 0.2; expect_messages "taken back: only its own" "withdrawn ${receipt% *}"
expect "what became of it" "$(ostrobar giver state taker.good "${receipt% *}")" done
expect "one that never says" "$(ostrobar giver send taker.silent text/plain x)" "ostrobar: it didn't answer"
expect "one that dies of it" "$(ostrobar giver send taker.dies text/plain x)" "None it stopped"; sleep 2.5; : >"$MESSAGE_LOG"
expect "one that hasn't said it manages the bar can't" "$(ostrobar giver manage | grep -c "hasn't said")" 1

echo "== asking"
ostrobar giver ask weather >/dev/null; expect_messages "who can is asked" asked
write_config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, ${extras_setting/\"taker.silent\": true, /} }"; sleep 1.6; expect "the other pill's answer comes back to the one that asked" "$(ostrobar giver ask weather)" 'taker.good={"temperature": 14}'
expect "again: what's kept" "$(ostrobar giver ask weather)" 'taker.good={"temperature": 14}'; expect_messages "without asking again" asked
write_config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, $extras_setting }"; sleep 1.6
expect "a question nobody has" "$(ostrobar giver ask riddle)" nothing

echo "== from outside"
ostrobar share send geo "geo:59.33,18.07" Stockholm; sleep 0.3; expect_messages "the one that shows it has it" "taker.show from outside: geo geo:59.33,18.07 Stockholm key=None"
expect "'share send' says so when no pill takes that type" "$(ostrobar share send picture file:///x)" "ostrobar: None of your pills can receive this"; expect "'share send' refuses something that isn't a type" "$(ostrobar share send '<b>' x)" "ostrobar: that isn't a type"
ostrobar share send text/plain 'a <b>bold</b> one' first; sleep 0.3; expect "the user is asked" "$(cat "$TEST_DIR/question")" "-a ostrobar -i document-send -A taker.dies=The dies -A taker.good=The good -A taker.silent=The silent -- Where do you want to send this? first
a &lt;b&gt;bold&lt;/b&gt; one"
ostrobar share send text/calendar second; sleep 0.3; expect "one question at a time" "$(pgrep -fc "^/bin/sh $TEST_DIR/bin/notify-send")" 1
echo taker.good >"$TEST_DIR/chosen-button"; sleep 0.6; expect_messages "and it goes where they say" "taker.good from outside: text/calendar second  key=None"
ostrobar share send text/calendar third; echo giver.stolen >"$TEST_DIR/chosen-button"; sleep 0.6; expect_messages "an answer that wasn't among the choices sends nothing" ""
expect "said to be on" "$(ostrobar share receivers | python3 -c 'import json, sys; print([receiver["id"] for receiver in json.load(sys.stdin) if not receiver["on"]])')" "['taker.off', 'taker.route']"
expect "one called as another's isn't taken" "$(grep -c 'giver.stolen' "$BAR_LOG")" "$(grep -c 'taker: started' "$BAR_LOG")"
write_config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\"] }, $extras_setting }"; sleep 1.6; expect "off the bar, it takes nothing" "$(ostrobar giver targets text/plain)" ""; expect "a pill that's off the bar has no commands" "$(ostrobar taker never)" "ostrobar: no \"taker\" (ostrobar commands lists what there is)"
finish 'Pillret ”nopill” finns inte' 'The pill "nopill" doesn.t exist' 'taker: (asked to|with a parcel in its hands)' 'taker: ended '
