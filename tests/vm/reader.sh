# bash tests/vm/reader.sh: the pills are told whether a screen reader runs: found by its name, or said in the config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $READS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/taker "$T/config/ostrobar/pills/"; export HEARD=/dev/null READER=$T/told; : >"$READER"
# told WHAT IS: waits up to 5 s until the pill has been told
told() { for _ in $(seq 50); do [ "$(tail -1 "$READER")" = "$2" ] && break; sleep 0.1; done; ok "$1" "$(tail -1 "$READER")" "$2"; }
reads() { python3 "$REPO/tests/vm/reader.py" "$1" >/dev/null & READS=$!; }
bar='"bar": { "left": ["taker"], "right": ["settings"] }'
config <<<"{ $bar }"; begin

for name in org.gnome.Orca1.Service org.gnome.Orca.Service org.stormux.Cthulhu1.Service org.stormux.Cthulhu.Service; do
    reads $name; told "$name is there" True; kill $READS; told "and gone" False
done
config <<<"{ $bar, \"screenReader\": true }"; told "the config says so" True
reads org.gnome.Orca1.Service; sleep 0.5; kill $READS; sleep 0.5; told "whatever comes and goes" True
config <<<"{ $bar }"; told "found again" False
o settings section bar; sleep 0.8; shot Virtual-1 reader-settings
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
