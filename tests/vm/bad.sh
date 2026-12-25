# bash tests/vm/bad.sh [FAULT…]: a pill that misbehaves, one way at a time. Each time it's only that pill that suffers:
# the example beside it keeps its program and takes clicks, and the bar's memory stays level.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SCREENSHOT_DIR:?}"/*.png
trap 'stop_bar; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")/badPill" "$TEST_DIR/config/ostrobar/pills/"
CGROUP_SLICE=/sys/fs/cgroup/user.slice/user-$(id -u).slice/user@$(id -u).service/app.slice/app-ostrobar.slice
bad_pill_pid() { pgrep -f 'python3 /.*/badPill/pill\.py' | head -1; }
scope_count() { ls -d "$CGROUP_SLICE"/*.scope 2>/dev/null | wc -l; }
configure_fault() { write_config <<<"{ \"bar\": { \"left\": [\"example\"], \"right\": [{ \"badPill\": { \"fault\": \"$1\" } }] } }"; }
remove_bad_pill() { write_config <<<'{ "bar": { "left": ["example"] } }'; }
bar_memory_mb() { awk '/^Pss:/{printf "%d", $2/1024}' /proc/$BAR_PID/smaps_rollup; }
screenshot_bar_ends() { grim -g "${2:-0,0 110x34}" "$TEST_DIR/l.png"; grim -g "1170,0 110x34" "$TEST_DIR/r.png"; magick "$TEST_DIR/l.png" "$TEST_DIR/r.png" +append "$SCREENSHOT_DIR/$1.png"; }
cpu_percent() { local ticks_before ticks_after; ticks_before=$(awk '{print $14+$15}' /proc/$1/stat); sleep ${2:-3}; ticks_after=$(awk '{print $14+$15}' /proc/$1/stat); echo $(((ticks_after - ticks_before) / ${2:-3})); }   # per cent
log_count() { grep -c -- "$1" "$BAR_LOG"; }
expect_example_unharmed() {   # the example, meanwhile: its program, and how soon a click shows
    expect "  the example runs on" "$(example_pid)" "$EXAMPLE_PID"
    move_cursor 600 400; grim -g "0,0 90x34" -t ppm - | md5sum >"$TEST_DIR/a"; move_cursor 30 17; ydotool click 0xC0 >/dev/null; move_cursor 600 400; sleep 0.2
    grim -g "0,0 110x34" -t ppm - | md5sum >"$TEST_DIR/b"; expect "  and takes a click" "$(cmp -s "$TEST_DIR/a" "$TEST_DIR/b" && echo no || echo yes)" yes
    local memory_now; memory_now=$(bar_memory_mb); expect "  the bar's memory is level ($MEMORY_BEFORE → $memory_now MB)" "$((memory_now < MEMORY_BEFORE + 15))" 1
}
start_well_behaved() {
    echo "== $1"; configure_fault well; start_bar; sleep 1.5; EXAMPLE_PID=$(example_pid); MEMORY_BEFORE=$(bar_memory_mb); BAD_PILL_PID=$(bad_pill_pid); expect "  it runs well first" "$([ -n "$BAD_PILL_PID" ] && echo yes)" yes
}
run_case() {
case $1 in
limits) start_well_behaved limits
    expect "each of the two pills has a systemd scope of its own" "$(scope_count)" 2
    scope_dir=$(ls -d "$CGROUP_SLICE"/*badPill.scope); expect "64 MB, half a core, no swap" "$(cat $scope_dir/memory.max $scope_dir/cpu.max $scope_dir/memory.swap.max | tr '\n' ' ')" "67108864 50000 100000 0 "
    scope_dir=$(ls -d "$CGROUP_SLICE"/*example.scope); expect "the usual ones" "$(cat $scope_dir/memory.max $scope_dir/cpu.max | tr '\n' ' ')" "536870912 100000 100000 " ;;
crash) start_well_behaved crash; configure_fault crash; sleep 2.2; screenshot_bar_ends crash-waits; sleep 22
    expect "started five times, then no more" "$(log_count 'badPill: ended')" 5; expect "the log says that the crashing pill stays stopped" "$(log_count 'it stays stopped')" 1
    expect "its own words are in the log" "$(log_count 'badPill: on purpose')" 5; screenshot_bar_ends crash-stopped; expect_example_unharmed
    click 1255 17; sleep 0.5; screenshot_bar_ends crash-card "0,0 400x34"; ydotool key 57:1 57:0; sleep 0.6; expect "the button on its card starts it again" "$(log_count 'badPill: ended')" 6 ;;
crash-once) start_well_behaved crash-once; configure_fault crash-once; sleep 3; screenshot_bar_ends crash-once; expect "one crash, and then it's well" "$(log_count 'badPill: ended') $(log_count 'stays stopped')" "1 0"; expect "the pill that crashed once runs again" "$([ -n "$(bad_pill_pid)" ] && echo yes)" yes; expect_example_unharmed ;;
nonsense) start_well_behaved nonsense; configure_fault nonsense; sleep 2; screenshot_bar_ends nonsense; grep 'badPill' "$BAR_LOG" | cut -c1-150
    expect "still the same program" "$(log_count 'badPill: ended')" 0; expect_example_unharmed ;;
"nothing good") echo "== nothing good"; configure_fault "nothing good"; start_bar; sleep 1; screenshot_bar_ends nothing-good; EXAMPLE_PID=$(example_pid); MEMORY_BEFORE=$(bar_memory_mb)
    expect "a warning where it would have been" "$(magick "$TEST_DIR/r.png" -crop 1x1+75+17 +repage -format '%[hex:p{0,0}]' info: | cut -c1-6 | grep -vc 111111) $(log_count 'badPill: ended')" "1 0"; expect_example_unharmed ;;
flood) start_well_behaved flood; configure_fault flood; sleep 4; screenshot_bar_ends flood; flooding_pid=$(bad_pill_pid)
    echo "     the bar $(cpu_percent $BAR_PID) % of a core, the pill $(cpu_percent $flooding_pid) %"; expect "the bar isn't kept busy" "$(($(cpu_percent $BAR_PID) < 30))" 1
    expect "nor its log" "$(($(wc -l <"$BAR_LOG") < 250))" 1; expect_example_unharmed ;;
memory) start_well_behaved memory; configure_fault memory; sleep 4; grep 'badPill: ended' "$BAR_LOG" | head -1; expect "stopped at its limit" "$(($(log_count 'more than its 64 MB') > 0))" 1; expect_example_unharmed ;;
processor) start_well_behaved processor; configure_fault processor; sleep 1.5; cpu_used=$(cpu_percent "$(bad_pill_pid)"); expect "held to half a core ($cpu_used %)" "$((cpu_used < 60))" 1; expect_example_unharmed ;;
hang) start_well_behaved hang; configure_fault hang; sleep 1.5; pid_before=$(bad_pill_pid); move_cursor 600 400; screenshot_bar_ends hang-before; click 1255 17; sleep 1; expect_example_unharmed; sleep 4.5; screenshot_bar_ends hang; expect "said not to answer" "$(log_count "badPill: doesn't answer")" 1
    sleep 11; screenshot_bar_ends hang-after; expect "a pill that doesn't answer is ended and started again" "$(log_count "badPill: ended (it didn't answer)") $([ "$(bad_pill_pid)" != "$pid_before" ] && [ -n "$(bad_pill_pid)" ] && echo other)" "1 other"; expect_example_unharmed ;;
slow) start_well_behaved slow; configure_fault slow; sleep 1.5; pid_before=$(bad_pill_pid); click 1255 17; sleep 5.5; screenshot_bar_ends slow; sleep 4; screenshot_bar_ends slow-after; expect "marked, and well again by itself" "$(log_count "doesn't answer") $(bad_pill_pid)" "1 $pid_before"; expect_example_unharmed ;;
child-process) start_well_behaved child-process; configure_fault child-process; sleep 1.5; child_pid=$(head -1 "$TEST_DIR/state/ostrobar/pills/badPill/child-pids"); expect "it started a program before it ended" "$([ -n "$child_pid" ] && echo yes)" yes; expect "what it started is gone with it" "$(running_count ${child_pid:-1})" 0; expect_example_unharmed ;;
will-not-end) start_well_behaved will-not-end; configure_fault will-not-end; sleep 1.5; stuck_pid=$(bad_pill_pid); remove_bad_pill; sleep 3.5; expect "one that won't end is ended" "$(kill -0 $stuck_pid 2>/dev/null && echo there || echo gone)" gone; expect_example_unharmed
    configure_fault will-not-end; sleep 1.5; stop_began=$(date +%s%N); stop_bar; stop_ended=$(date +%s%N); expect "and doesn't hold the bar's end up ($(((stop_ended - stop_began) / 1000000)) ms)" "$(((stop_ended - stop_began) / 1000000 < 2800))" 1; expect "nothing is left" "$(scope_count)" 0 ;;
killed) start_well_behaved "the bar killed"; configure_fault will-not-end; sleep 1.5; kill -9 $BAR_PID; sleep 0.5; expect "one that hangs is left" "$(scope_count)" 1; configure_fault well; start_bar; sleep 1; expect "and stopped by the next bar" "$(log_count 'left by an earlier bar') $(scope_count)" "1 2" ;;
changed) start_well_behaved changed; touch "$TEST_DIR/config/ostrobar/pills/badPill/pill.py"; sleep 1.5; expect "a changed program is started again" "$([ "$(bad_pill_pid)" != "$BAD_PILL_PID" ] && echo other)" other; expect "not as a crash" "$(log_count 'badPill: ended')" 0; expect_example_unharmed ;;
missing) echo "== missing"; write_config <<<'{ "language": "sv", "bar": { "left": ["example", "nopill", "clock", "later"], "wrong": 1 } }'; start_bar; screenshot_bar_ends missing "0,0 400x34"; screenshot Virtual-1 missing-all; grep '^warn' "$BAR_LOG"
    mkdir -p "$TEST_DIR/config/ostrobar/pills/later"; printf 'from ostrobar import Pill\npill = Pill()\npill.show(text="here", icon="folder")\npill.run()\n' >"$TEST_DIR/config/ostrobar/pills/later/pill.py"; sleep 1.8; screenshot_bar_ends missing-later "0,0 400x34"; expect "one that's made later comes by itself" "$(log_count 'later: started')" 1 ;;
python) echo "== python"; write_config <<<'{ "language": "sv", "bar": { "left": ["pythonExample", { "pythonExample": { "warnAt": 0.01 } }] } }'; start_bar; sleep 1; screenshot_bar_ends python "0,0 400x34"; program_count=$(pgrep -fc 'python3 /.*/pythonExample/pill\.py'); expect "a program for each entry" "$program_count" 2
    write_config <<<'{ "language": "en", "bar": { "left": ["pythonExample"] } }'; sleep 2; expect "and one is left, in another language" "$(pgrep -fc 'python3 /.*/pythonExample/pill\.py')" 1; screenshot_bar_ends python-one "0,0 400x34"
    awk '/^Pss:/{printf "     a Python pill: %.1f MB\n", $2/1024}' /proc/$(pgrep -f 'python3 /.*/pythonExample/pill\.py' | head -1)/smaps_rollup ;;
esac
kill -0 $BAR_PID 2>/dev/null && stop_bar
}
if [ $# = 0 ]; then set -- limits crash crash-once nonsense "nothing good" flood memory processor hang slow child-process will-not-end killed changed missing python; fi
for fault in "$@"; do run_case "$fault"; done
finish 'badPill: ' 'Pillret ”(later|nopill)” finns inte'
