# bash tests/vm/reader.sh: the pills are told whether a screen reader runs: found by its name, or said in the config. And what the bar
# tells one, besides the names: that a pill opens a card, and places in lists.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $SCREEN_READER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{taker,recorded,simple} "$TEST_DIR/config/ostrobar/pills/"; export MESSAGE_LOG=/dev/null SCREEN_READER_LOG=$TEST_DIR/told RECORDINGS=$REPO/recordings/trial; : >"$SCREEN_READER_LOG"
# expect_told WHAT IS: waits up to 5 s until the pill has been told
expect_told() { for _ in $(seq 50); do [ "$(tail -1 "$SCREEN_READER_LOG")" = "$2" ] && break; sleep 0.1; done; expect "$1" "$(tail -1 "$SCREEN_READER_LOG")" "$2"; }
start_screen_reader() { python3 "$REPO/tests/vm/reader.py" "$1" >/dev/null & SCREEN_READER_PID=$!; }
bar_config='"bar": { "left": ["taker"], "right": ["settings"] }'
write_config <<<"{ $bar_config }"; start_bar

for service_name in org.gnome.Orca1.Service org.gnome.Orca.Service org.stormux.Cthulhu1.Service org.stormux.Cthulhu.Service; do
    start_screen_reader $service_name; expect_told "$service_name is there" True; kill $SCREEN_READER_PID; expect_told "the pill is told when $service_name ends" False
done
write_config <<<"{ $bar_config, \"screenReader\": true }"; expect_told "the config says so" True
start_screen_reader org.gnome.Orca1.Service; sleep 0.5; kill $SCREEN_READER_PID; sleep 0.5; expect_told "whatever comes and goes" True
write_config <<<"{ $bar_config }"; expect_told "without the setting, the pill is told that no screen reader runs" False
ostrobar settings section bar; sleep 0.8; screenshot Virtual-1 reader-settings
press_key $ESC $ESC

focused_details() { sleep "${1:-0.6}"; python3 "$REPO/tests/vm/about.py"; }
write_config <<<'{ "keyboardStart": "left", "bar": { "left": [{ "recorded": { "play": "list" } }, "simple"], "right": ["settings"] } }'; sleep 1.5
ostrobar bar nav; expect "a pill that opens a card: its peek doesn't count" "$(focused_details)" "opens a card, closed"
press_key $DOWN; expect "the first in a list" "$(focused_details 1)" "$(python3 - <<P
import json, re
rows = len(set(re.findall(r'"id": "(row\d+)"', open("$RECORDINGS/list.jsonl").read())))
print(f"1 of {rows}")
P
)"
press_key $DOWN; expect "↓ goes to the second in the list, with its number" "$(focused_details | cut -d' ' -f1)" 2
press_key $ESC; expect "after Esc the pill says that its card is closed" "$(focused_details)" "opens a card, closed"; press_key $ESC

grep -iE 'warn|error|panick' "$BAR_LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
