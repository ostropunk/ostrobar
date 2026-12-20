# bash tests/vm/live.sh: pills built, replaced, removed and added while the bar runs. The bar and the other pills run on.
cd "$(dirname "$0")/../.." || exit 1
cargo build --release 2>&1 | grep -E "^error" -A6; [ "${PIPESTATUS[0]}" = 0 ] || { echo "it doesn't build"; exit 1; }
. tests/vm/probe.sh; SOURCE=pills/example/src/main.rs; cp "$SOURCE" "$T/source"
trap 'end; cp "$T/source" "$SOURCE"; cargo build --release -p ostrobar-example 2>/dev/null; rm -rf "${T:?}"' EXIT
one() { cargo build --release -p "$1" 2>&1 | grep "Compiling" | sed 's/ *Compiling \([^ ]*\).*/\1/' | paste -sd' '; }
others() { echo "$(pgrep -x ostrobar-rs) $(pgrep -x ostrobar-clock)"; }
tabs() { "$BIN" bar pills | python3 -c 'import json, sys; print(*[p["pill"] for p in json.load(sys.stdin)])'; }
one ostrobar-example >/dev/null   # (the first time, what it's built on too)
config <<<'{ "bar": { "left": ["clock", "example"] } }'; begin; sleep 1; was=$(others); made=$(stat -c %Y "$BIN"); old=$(pill)

echo "== a new version"
sed -i 's/"app"/"settings"/' "$SOURCE"; ok "only the pill is built" "$(one ostrobar-example)" ostrobar-example; sleep 2
ok "the new one runs" "$([ "$(pill)" != "$old" ] && [ "$(pills)" = 1 ] && echo new)" new; ok "the bar and the clock run on" "$(others)" "$was"; ok "and the bar is the same file" "$(stat -c %Y "$BIN")" "$made"

echo "== removed, and back"
config <<<'{ "bar": { "left": ["clock"] } }'; sleep 2; ok "off the bar: it ends" "$(pills) $(tabs)" "0 clock"
config <<<'{ "bar": { "left": ["clock", "example"] } }'; sleep 2; mv target/release/ostrobar-example "$T/example"; pkill -x ostrobar-exampl; sleep 3
ok "its program is gone: the others run on" "$(pills) $(others)" "0 $was"
mv "$T/example" target/release/ostrobar-example; sleep 3; ok "it's back: it runs" "$(pills) $(others)" "1 $was"

echo "== one from outside the repository"
mkdir -p "$T/mine/src" "$T/config/ostrobar/pills/mine"; cp pills/example/src/main.rs "$T/mine/src"; cp Cargo.lock "$T/mine"
cat >"$T/mine/Cargo.toml" <<C
[package]
name = "mine"
version = "0.1.0"
edition = "2024"
[dependencies]
ostrobar-pill = { path = "$REPO/crates/pill" }
ostrobar-protocol = { path = "$REPO/crates/protocol" }
C
(cd "$T/mine" && cargo build --offline --release 2>&1 | grep -E "^error" -A6)
echo '{ "api": 1 }' >"$T/config/ostrobar/pills/mine/MineConfig.json"; config <<<'{ "bar": { "left": ["clock", "mine"] } }'; sleep 1; cp "$T/mine/target/release/mine" "$T/config/ostrobar/pills/mine/pill"; sleep 3
ok "it's added while the bar runs" "$(tabs) $(others)" "clock mine $was"

echo "== a new bar"
end; mkdir -p "$T/bin"; printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; : >"$T/said"; export PATH=$T/bin:$PATH
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
runs() { [ "$(stat -Lc %i "/proc/$(pgrep -x ostrobar-rs)/exe")" = "$(stat -c %i "$BIN")" ] && echo "the new one" || echo "the old one"; }
replace() { cp "$BIN" "$BIN.new"; mv "$BIN.new" "$BIN"; }
config <<<'{ "bar": { "left": ["clock", "notification"] } }'; begin; sleep 1; before=$(pgrep -x ostrobar-clock); LOCK=/var/lib/pacman/db.lck
sudo touch $LOCK; replace; sleep 2; ok "not while pacman is at work" "$(runs)" "the old one"; sudo rm $LOCK
ok "it takes the old one's place" "$(soon runs "the new one")" "the new one"; ok "with its pills, each once" "$(soon 'tabs 2>/dev/null' "clock notification") $(pgrep -xc ostrobar-clock) $([ "$(pgrep -x ostrobar-clock)" != "$before" ] && echo new)" "clock notification 1 new"
ok "and says so, once" "$(soon 'grep -c "ostrobar was updated" "$T/said"' 1)" 1
config <<<'{ "bar": { "left": ["clock", "notification"] }, "reload": "never" }'; sleep 1; replace; sleep 2; ok "not when it isn't wanted" "$(runs)" "the old one"
grep -iE 'panick' "$LOG"; echo "$BAD failed"
