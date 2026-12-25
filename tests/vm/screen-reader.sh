# bash tests/vm/screen-reader.sh: the pills are told whether a screen reader runs: found by its name, or said in the config. And what the bar
# tells one, besides the names: that a pill opens a card, and places in lists.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $SCREEN_READER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{taker,recorded,simple} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=/dev/null SCREEN_READER_LOG=$TEST_DIR/screen-reader-changes RECORDINGS=$REPO/recordings/trial; : >"$SCREEN_READER_LOG"
# expect_screen_reader_told WHAT IS: waits up to 5 s until the pill has been told
expect_screen_reader_told() { for _ in $(seq 50); do [ "$(tail -1 "$SCREEN_READER_LOG")" = "$2" ] && break; sleep 0.1; done; expect "$1" "$(tail -1 "$SCREEN_READER_LOG")" "$2"; }
start_screen_reader() { python3 "$REPO/tests/vm/fake_screen_reader.py" "$1" >/dev/null & SCREEN_READER_PID=$!; }
bar_config='"bar": { "left": ["taker"], "right": ["settings"] }'
write_config <<<"{ $bar_config }"; start_bar

for service_name in org.gnome.Orca1.Service org.gnome.Orca.Service org.stormux.Cthulhu1.Service org.stormux.Cthulhu.Service; do
    start_screen_reader $service_name; expect_screen_reader_told "$service_name is there" True; kill $SCREEN_READER_PID; expect_screen_reader_told "the pill is told when $service_name ends" False
done
write_config <<<"{ $bar_config, \"screenReader\": true }"; expect_screen_reader_told "the config says so" True
start_screen_reader org.gnome.Orca1.Service; sleep 0.5; kill $SCREEN_READER_PID; sleep 0.5; expect_screen_reader_told "whatever comes and goes" True
write_config <<<"{ $bar_config }"; expect_screen_reader_told "without the setting, the pill is told that no screen reader runs" False
ostrobar settings section bar; sleep 0.8; screenshot Virtual-1 reader-settings
press_key $ESC $ESC

details_after() { sleep "${1:-0.6}"; focused_details; }
write_config <<<'{ "keyboardStart": "left", "bar": { "left": [{ "recorded": { "play": "list" } }, "simple"], "right": ["settings"] } }'; sleep 1.5
ostrobar bar toggleKeyboard; expect "a pill that opens a card: its peek doesn't count" "$(details_after)" "opens a card, closed"
press_key $DOWN; expect "the first in a list" "$(details_after 1)" "$(python3 - <<P
import json, re
rows = len(set(re.findall(r'"id": "(row\d+)"', open("$RECORDINGS/list.jsonl").read())))
print(f"1 of {rows}")
P
)"
press_key $DOWN; expect "↓ goes to the second in the list, with its number" "$(details_after | cut -d' ' -f1)" 2
press_key $ESC; expect "after Esc the pill says that its card is closed" "$(details_after)" "opens a card, closed"; press_key $ESC

finish
