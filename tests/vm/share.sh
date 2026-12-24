# bash tests/vm/share.sh: commands from outside, and pills that send things to each other and ask each other.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{giver,taker} "$T/config/ostrobar/pills/"; export HEARD=$T/heard; : >"$HEARD"
extras='"extras": { "taker.good": true, "taker.silent": true, "taker.dies": true, "taker.show": true, "taker.note": true, "taker.off": false }'
config <<<"{ \"theme\": \"gruvbox/dark\", \"bar\": { \"left\": [\"example\", \"giver\", \"taker\", \"nopill\"] }, $extras }"
heard() { ok "$1" "$(paste -sd';' "$HEARD")" "$2"; : >"$HEARD"; }
"$BIN" bar nav >/dev/null 2>&1; ok "no bar: it says so, and fails" "$? $(o theme get)" "1 ostrobar: the bar isn't running"
# A stand-in for notify-send. It writes down what it is told, and gives an answer once there is one.
mkdir "$T/bin"; printf '#!/bin/sh\necho "$*" >"%s/asks"; rm -f "%s/choice"\nwhile [ ! -s "%s/choice" ]; do sleep 0.1; done; cat "%s/choice"\n' "$T" "$T" "$T" "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; export PATH=$T/bin:$PATH
begin; point 600 600

echo "== commands"
ok "the theme" "$(o theme get)" gruvbox/dark; ok "another for now" "$(o theme set nord)" nord/dark; ok "light" "$(o theme set gruvbox; o theme light)" "$(printf 'gruvbox/dark\ngruvbox/light')"; shot Virtual-1 light
ok "toggled" "$(o theme toggle)" gruvbox/dark; o theme set nope >/dev/null; ok "one there isn't: not 0" "$?" 1
ok "the language" "$(o lang set sv) $(o lang get)" "sv sv"; ok "what's wrong, in it" "$(o config problems | grep -c 'finns inte. Kontrollera stavningen')" 1
o theme set nord >/dev/null; end; begin; ok "kept over a restart" "$(o theme get) $(o lang get)" "nord/dark sv"
config <<<"{ \"theme\": \"dracula/dark\", \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, $extras }"; sleep 1.6; ok "until the config has another" "$(o theme get) $(o lang get)" "dracula/dark sv"; o lang set en >/dev/null
ok "a pill's own" "$(o example count)" 0; point 600 600; click 30 17; ok "after a click" "$(o example count) $(o example reset)" "1 0"
o giver fail >/dev/null; ok "one that fails: not 0" "$?" 1; ok "with its words" "$(o giver fail)" "ostrobar: failed"
ok "where the pills are" "$(o bar pills | python3 -c 'import json, sys; print([(p["pill"], p["edge"], p["open"]) for p in json.load(sys.stdin)])')" "[('example', 'top', None), ('giver', 'top', None), ('taker', 'top', None)]"
ok "what there is for one" "$(o example | paste -sd,)" "example count,example reset"; ok "all" "$(o commands | grep -c .)" 50; o fly away >/dev/null; ok "one there isn't" "$?" 1
a=$(date +%s); o taker never; b=$(date +%s); ok "one that's never answered ends" "$((b - a >= 9 && b - a < 13))" 1
ok "one that dies with it" "$(o taker die)" "ostrobar: it stopped"; sleep 2.5
o giver open >/dev/null; sleep 0.5; ok "a pill opens its own card" "$(o bar pills | grep -o '"open":"full"')" '"open":"full"'; shot Virtual-1 own; o giver close >/dev/null; sleep 0.4; ok "and closes it" "$(o bar pills | grep -c '"open":"full"')" 0
o bar navTo taker; sleep 0.4; shot Virtual-1 onto; ydotool key 1:1 1:0; sleep 0.3

echo "== sending"
ok "who takes it: those that are on, and its own" "$(o giver targets text/plain)" "taker.dies,taker.good,taker.silent"
r=$(o giver send taker.good text/plain hello); ok "taken" "${r#* }" kept; heard "what came" "taker.good from giver: text/plain hello  key=None"
ok "the same thing has the same id" "$(o giver send taker.good text/plain hello)" "$r"; ok "the last one used comes first" "$(o giver targets text/plain)" "taker.good,taker.dies,taker.silent"
ok "not taken, and why" "$(o giver send taker.good text/plain bad)" "None not that one"; ok "to nobody" "$(o giver send taker.off text/plain x)" "None there's nobody who takes it"; : >"$HEARD"
o giver withdraw taker.good "${r% *}" >/dev/null; o giver withdraw taker.good other:1 >/dev/null; sleep 0.2; heard "taken back: only its own" "withdrawn ${r% *}"
ok "what became of it" "$(o giver state taker.good "${r% *}")" done
ok "one that never says" "$(o giver send taker.silent text/plain x)" "ostrobar: it didn't answer"
ok "one that dies of it" "$(o giver send taker.dies text/plain x)" "None it stopped"; sleep 2.5; : >"$HEARD"
ok "one that hasn't said it manages the bar can't" "$(o giver manage | grep -c "hasn't said")" 1

echo "== asking"
o giver ask weather >/dev/null; heard "who can is asked" asked
config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, ${extras/\"taker.silent\": true, /} }"; sleep 1.6; ok "and answers" "$(o giver ask weather)" 'taker.good={"temperature": 14}'
ok "again: what's kept" "$(o giver ask weather)" 'taker.good={"temperature": 14}'; heard "without asking again" asked
config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\", \"taker\"] }, $extras }"; sleep 1.6
ok "a question nobody has" "$(o giver ask riddle)" nothing

echo "== from outside"
o share send geo "geo:59.33,18.07" Stockholm; sleep 0.3; heard "the one that shows it has it" "taker.show from outside: geo geo:59.33,18.07 Stockholm key=None"
ok "nobody" "$(o share send picture file:///x)" "ostrobar: None of your pills can receive this"; ok "nonsense" "$(o share send '<b>' x)" "ostrobar: that isn't a type"
o share send text/plain 'a <b>bold</b> one' first; sleep 0.3; ok "the user is asked" "$(cat "$T/asks")" "-a ostrobar -i document-send -A taker.dies=The dies -A taker.good=The good -A taker.silent=The silent -- Where do you want to send this? first
a &lt;b&gt;bold&lt;/b&gt; one"
o share send text/calendar second; sleep 0.3; ok "one question at a time" "$(pgrep -fc "^/bin/sh $T/bin/notify-send")" 1
echo taker.good >"$T/choice"; sleep 0.6; heard "and it goes where they say" "taker.good from outside: text/calendar second  key=None"
o share send text/calendar third; echo giver.stolen >"$T/choice"; sleep 0.6; heard "nowhere else" ""
ok "said to be on" "$(o share catalog | python3 -c 'import json, sys; print([r["id"] for r in json.load(sys.stdin) if not r["on"]])')" "['taker.off', 'taker.route']"
ok "one called as another's isn't taken" "$(grep -c 'giver.stolen' "$LOG")" "$(grep -c 'taker: started' "$LOG")"
config <<<"{ \"bar\": { \"left\": [\"example\", \"giver\"] }, $extras }"; sleep 1.6; ok "off the bar, it takes nothing" "$(o giver targets text/plain)" ""; ok "nor commands" "$(o taker never)" "ostrobar: no \"taker\" (ostrobar commands lists what there is)"
grep -E "WARNING|CRITICAL|panick|^error" "$LOG" | sort | uniq -c
echo "$BAD failed"
