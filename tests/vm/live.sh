# bash tests/vm/live.sh: pills built, replaced, removed and added while the bar runs. The bar and the other pills run on.
cd "$(dirname "$0")/../.." || exit 1
cargo build --release 2>&1 | grep -E "^error" -A6; [ "${PIPESTATUS[0]}" = 0 ] || { echo "it doesn't build"; exit 1; }
. tests/vm/probe.sh; PILL_SOURCE=pills/example/src/main.rs; cp "$PILL_SOURCE" "$TEST_DIR/source"
trap 'stop_bar; cp "$TEST_DIR/source" "$PILL_SOURCE"; cargo build --release -p ostrobar-example 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
build_package() { cargo build --release -p "$1" >"$TEST_DIR/build" 2>&1 || fail "$1 can't be built: $(grep -m1 '^error' "$TEST_DIR/build")" >&2; sed -n 's/^ *Compiling \([^ ]*\).*/\1/p' "$TEST_DIR/build" | paste -sd' '; }
other_pids() { echo "$(pgrep -x ostrobar) $(pgrep -x ostrobar-clock)"; }
build_package ostrobar-example >/dev/null   # The first time, this also builds what the pill depends on.
write_config <<<'{ "bar": { "left": ["clock", "example"] } }'; start_bar; sleep 1; pids_before=$(other_pids); bar_built_at=$(stat -c %Y "$BIN"); old_pid=$(example_pid)

echo "== a new version"
sed -i 's/"app"/"settings"/' "$PILL_SOURCE"; expect "only the pill is built" "$(build_package ostrobar-example)" ostrobar-example; sleep 2
expect "the new one runs" "$([ "$(example_pid)" != "$old_pid" ] && [ "$(example_count)" = 1 ] && echo new)" new; expect "the bar and the clock run on" "$(other_pids)" "$pids_before"; expect "and the bar is the same file" "$(stat -c %Y "$BIN")" "$bar_built_at"

echo "== removed, and back"
write_config <<<'{ "bar": { "left": ["clock"] } }'; sleep 2; expect "off the bar: it ends" "$(example_count) $(pills_on_bar)" "0 clock"
write_config <<<'{ "bar": { "left": ["clock", "example"] } }'; sleep 2; mv target/release/ostrobar-example "$TEST_DIR/example"; pkill -x ostrobar-exampl; sleep 3
expect "its program is gone: the others run on" "$(example_count) $(other_pids)" "0 $pids_before"
mv "$TEST_DIR/example" target/release/ostrobar-example; sleep 3; expect "it's back: it runs" "$(example_count) $(other_pids)" "1 $pids_before"

echo "== one from outside the repository"
mkdir -p "$TEST_DIR/mine/src" "$TEST_DIR/config/ostrobar/pills/mine"; cp pills/example/src/main.rs "$TEST_DIR/mine/src"; cp Cargo.lock "$TEST_DIR/mine"
cat >"$TEST_DIR/mine/Cargo.toml" <<C
[package]
name = "mine"
version = "0.1.0"
edition = "2024"
[dependencies]
ostrobar-pill = { path = "$REPO/crates/pill" }
ostrobar-protocol = { path = "$REPO/crates/protocol" }
C
(cd "$TEST_DIR/mine" && cargo build --offline --release 2>&1 | grep -E "^error" -A6)
echo '{ "api": 1 }' >"$TEST_DIR/config/ostrobar/pills/mine/MineConfig.json"; write_config <<<'{ "bar": { "left": ["clock", "mine"] } }'; sleep 1; cp "$TEST_DIR/mine/target/release/mine" "$TEST_DIR/config/ostrobar/pills/mine/pill"; sleep 3
expect "it's added while the bar runs" "$(pills_on_bar) $(other_pids)" "clock mine $pids_before"

echo "== a new bar"
stop_bar; mkdir -p "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; : >"$TEST_DIR/notifications"; export PATH=$TEST_DIR/bin:$PATH
running_version() { [ "$(stat -Lc %i "/proc/$(pgrep -x ostrobar)/exe")" = "$(stat -c %i "$BIN")" ] && echo "the new one" || echo "the old one"; }
replace_program() { cp "$BIN" "$BIN.new"; mv "$BIN.new" "$BIN"; }
write_config <<<'{ "bar": { "left": ["clock", "notification"] } }'; start_bar; sleep 1; clock_pid_before=$(pgrep -x ostrobar-clock); PACMAN_LOCK=/var/lib/pacman/db.lck
sudo touch $PACMAN_LOCK; replace_program; sleep 2; expect "not while pacman is at work" "$(running_version)" "the old one"; sudo rm $PACMAN_LOCK
expect "it takes the old one's place" "$(wait_until running_version "the new one")" "the new one"; expect "with its pills, each once" "$(wait_until 'pills_on_bar 2>/dev/null' "clock notification") $(pgrep -xc ostrobar-clock) $([ "$(pgrep -x ostrobar-clock)" != "$clock_pid_before" ] && echo new)" "clock notification 1 new"
expect "and says so, once" "$(wait_until 'grep -c "ostrobar has been updated" "$TEST_DIR/notifications"' 1)" 1
clock_pid_before=$(pgrep -x ostrobar-clock); "$BIN" restart; expect "asked to, it starts again" "$(wait_until 'clock_pid=$(pgrep -x ostrobar-clock); [[ $clock_pid =~ ^[0-9]+$ && $clock_pid != "$clock_pid_before" ]] && echo new' new)" new
expect "the same one: nothing's said of an update" "$(wait_until 'pills_on_bar 2>/dev/null' "clock notification"; sleep 1; grep -c "ostrobar has been updated" "$TEST_DIR/notifications")" "$(printf 'clock notification\n1')"
write_config <<<'{ "bar": { "left": ["clock", "notification"] }, "afterUpdate": "never" }'; sleep 1; replace_program; sleep 2; expect "not when it isn't wanted" "$(running_version)" "the old one"

echo "== what's new"
stop_bar; cp CHANGELOG.md "$TEST_DIR/changelog"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\ncase "$*" in *news=*) echo news;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; printf '#!/bin/sh\ncat "$1" >"%s/opened"\n' "$TEST_DIR" >"$TEST_DIR/bin/xdg-open"; chmod +x "$TEST_DIR/bin/xdg-open"; : >"$TEST_DIR/notifications"
write_config <<<'{ "bar": { "left": ["clock", "notification"] } }'; start_bar; wait_until 'pills_on_bar 2>/dev/null' "clock notification" >/dev/null; sleep 1; expect "nothing's new: nothing's said" "$(grep -c updated "$TEST_DIR/notifications")" 0
stop_bar; trap 'stop_bar; cp "$TEST_DIR/source" "$PILL_SOURCE"; cp "$TEST_DIR/changelog" CHANGELOG.md; cargo build --release -p ostrobar-example 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
sed -i 's/^## Unreleased$/&\n\n- **A made-up change**: it does more./' CHANGELOG.md; start_bar
expect "a new entry is told of" "$(wait_until 'grep -c "ostrobar has been updated • A made-up change" "$TEST_DIR/notifications"' 1)" 1; expect "its button opens what came, and only that" "$(wait_until 'cat "$TEST_DIR/opened" 2>/dev/null' "- **A made-up change**: it does more.")" "- **A made-up change**: it does more."
"$BIN" restart; sleep 2; expect "after one more restart the update isn't told of again" "$(grep -c "ostrobar has been updated" "$TEST_DIR/notifications")" 1; cp "$TEST_DIR/changelog" CHANGELOG.md

echo "== its log"
stop_bar; write_config <<<'{ "bar": { "left": ["clock", "nosuch"] }, "services": ["notification"] }'; log_start=$(date +'%F %T'); "$BIN" >/dev/null 2>&1 & BAR_PID=$!; disown
bar_journal() { "$BIN" log --since="$log_start" -o cat --no-pager "$@"; }
wait_for_bar() { wait_until '"$BIN" bar pills >/dev/null 2>&1 && echo yes' yes >/dev/null; }; wait_for_bar
expect "nobody reads its stderr: the journal does" "$(wait_until 'bar_journal | grep -c "^clock: started"' 1) $(bar_journal -p warning | grep -c '^clock: started') $(bar_journal -p warning | grep -c nosuch)" "1 0 1"
"$BIN" restart; expect "after a restart too" "$(wait_until 'bar_journal | grep -c "^clock: started"' 2)" 2
wait_for_bar; "$BIN" report >"$TEST_DIR/report" 2>/dev/null; expect "'ostrobar report' has its five parts, the pills, and the unknown pill in the config" "$(grep -c '^## ' "$TEST_DIR/report") $(grep -oE '(on the bar|alone): .*' "$TEST_DIR/report" | paste -sd' ') $(sed -n "/^## Config/,/^## Log/p" "$TEST_DIR/report" | grep -c nosuch)" "5 on the bar: clock alone: notification 1"
stop_bar; "$BIN" report >"$TEST_DIR/report" 2>/dev/null; expect "without a bar" "$(grep -c "the bar doesn't answer" "$TEST_DIR/report")" 1
finish 'Your pill "(example|mine)" has no program' 'example: ended'
