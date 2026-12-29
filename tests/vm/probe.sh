# Helpers for the tests in this folder: `. tests/vm/probe.sh`. They need the test VM, with a Hyprland session, grim, ydotool and
# this repository built. The bar gets a home folder of its own, so that nobody's files are touched. Every wait has a limit.
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
# Each test has a folder of its own for its pictures, so that a whole round of tests can be looked at afterwards.
SCREENSHOT_DIR=${SCREENSHOT_DIR:-/tmp/shots/$(basename "$0" .sh)}; rm -f "${SCREENSHOT_DIR:?}"/*.png; TEST_DIR=$(mktemp -d); mkdir -p "$SCREENSHOT_DIR" "$TEST_DIR/config/ostrobar" "$TEST_DIR/state"
export XDG_CONFIG_HOME=$TEST_DIR/config XDG_STATE_HOME=$TEST_DIR/state YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
CONFIG=$TEST_DIR/config/ostrobar/config.json; BAR_LOG=$TEST_DIR/log EARLIER_LOGS=$TEST_DIR/earlier-logs; FAILED_COUNT=0
BIN=${BIN:-$REPO/target/release/ostrobar}
# Everything that a test starts inherits this, so that own_pids finds it, also when what started it has ended.
export OSTROBAR_TEST_DIR=$TEST_DIR
# A window that something else has left open covers the wallpaper, has a title and takes the place of the test's own windows.
other_windows=$(timeout 5 hyprctl clients 2>/dev/null | sed -n 's/^\s*title: //p' | paste -sd,)
[ -z "$other_windows" ] || echo "     there are windows here already, so checks of what is on the screen may fail: $other_windows"
# fail TEXT: prints that a check has failed, and counts it. Don't use it, or a check, in $(…) or after |, where the count is lost
fail() { echo "FAIL $1"; FAILED_COUNT=$((FAILED_COUNT + 1)); }
# expect TITLE VALUE WANTED: the title says what should have happened, so that a FAIL line can be understood by itself
expect() { if [ $# != 3 ]; then fail "$1: expect got $# values instead of 3"; elif [ "$2" = "$3" ]; then echo "ok   $1"; else fail "$1: \"$2\", not \"$3\""; fi; }
# expect_none TITLE PATTERN EXAMPLE SEARCHED…: checks that nothing in the files, folders or <(command)s SEARCHED matches PATTERN, for grep -E.
# So that a search for something that is misspelled, or that the bar now calls something else, doesn't pass, each part of PATTERN between | has to be
# in EXAMPLE: the source or the language file that has the text, or the file that the test put it in. There has to be something to search, too.
expect_none() {
    local title=$1 pattern=$2 example=$3 parts part hits; [ $# -ge 4 ] || { fail "$1: expect_none got nothing to search"; return; }; shift 3
    grep -arh '' "$example" >"$TEST_DIR/example" 2>/dev/null; IFS='|' read -ra parts <<<"$pattern"
    for part in "${parts[@]}"; do grep -aqE -- "$part" "$TEST_DIR/example" || { fail "$title: the test has to be changed, since \"$part\" isn't in its example"; return; }; done
    grep -arh '' "$@" >"$TEST_DIR/searched" 2>"$TEST_DIR/search-errors"
    [ ! -s "$TEST_DIR/search-errors" ] || { fail "$title: $(head -1 "$TEST_DIR/search-errors")"; return; }
    [ -s "$TEST_DIR/searched" ] || { fail "$title: there was nothing to search"; return; }
    hits=$(grep -aE -- "$pattern" "$TEST_DIR/searched" | head -3); [ -z "$hits" ] && echo "ok   $title" || fail "$title: ${hits:0:300}"
}
# wait_until COMMAND WANTED [TENTHS]: runs COMMAND until it prints WANTED or the time is up, and prints what it said last
wait_until() { for _ in $(seq "${3:-80}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
# expect_soon TITLE COMMAND WANTED: waits until COMMAND prints WANTED. expect_output_soon TITLE COMMAND PATTERN: until a line of what it prints matches
expect_soon() { expect "$1" "$(wait_until "$2" "$3" 50)" "$3"; }
expect_output_soon() { for _ in $(seq 60); do eval "$2" 2>/dev/null | grep -q -- "$3" && { echo "ok   $1"; return; }; sleep 0.1; done; fail "$1: $(eval "$2" 2>&1 | tail -5)"; }
write_config() { cat >"$CONFIG"; }
# The previous test may have left the pointer on a tab, so move it away before the bar starts.
# launch_bar LOG: starts the bar, and sets BAR_PID to the bar itself and not to the program that restarts it after a crash
launch_bar() { "$BIN" >>"$1" 2>&1 & disown; BAR_PID=$(for _ in $(seq 40); do pgrep -P $! -x ostrobar && break; sleep 0.05; done); }
kill_restarter() { pkill -x ostrobar-restar; }       # Linux cuts a process's name after 15 characters.
start_bar() { pkill -x qs; kill_restarter; pkill -x ostrobar; move_cursor 900 600; sleep 0.3; cat "$BAR_LOG" >>"$EARLIER_LOGS" 2>/dev/null; : >"$BAR_LOG"; launch_bar "$BAR_LOG"; wait_until "[ \$(layer_count) -gt 0 ] && echo up" up 20 >/dev/null; sleep 1.2; kill -0 $BAR_PID || { cat "$BAR_LOG"; exit 1; }; }
example_pid() { pgrep -x ostrobar-exampl || echo "(none)"; }
stop_bar() { kill_restarter; kill $BAR_PID 2>/dev/null; for _ in $(seq 40); do kill -0 $BAR_PID 2>/dev/null || return 0; sleep 0.1; done; echo "it didn't end"; kill -9 $BAR_PID; }
layer_count() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar'; }
# The space that a side bar takes from the screen.
side_bar_width() { timeout 5 hyprctl monitors -j | python3 -c 'import json, sys; print(max(monitor["reserved"][0] for monitor in json.load(sys.stdin)))'; }
# running_count PID…: how many of the processes are still running. One that has ended but that nobody has asked about yet doesn't count
running_count() { local pid count=0; for pid in "$@"; do grep -qE '^State:\s+[^ZX]' "/proc/$pid/status" 2>/dev/null && count=$((count + 1)); done; echo $count; }
example_count() { pgrep -xc ostrobar-exampl; }       # Linux cuts a process's name after 15 characters.
# When Hyprland moves the pointer by itself, it sends no wl_pointer.frame, so GTK doesn't notice. The last pixel is therefore a real movement.
move_cursor() { timeout 5 hyprctl dispatch "hl.dsp.cursor.move({x = $(($1 - 1)), y = $2})" >/dev/null; timeout 5 ydotool mousemove -x 1 -y 0 >/dev/null; sleep 0.2; }
click() { move_cursor $1 $2; timeout 5 ydotool click ${3:-0xC0} >/dev/null; sleep 0.4; }
# use_example_providers: the weather and the departures can use the made-up examples. A request to a real service is refused, and written to
# $TEST_DIR/requests
use_example_providers() {
    PROVIDERS_DIR=$TEST_DIR/config/ostrobar/providers; mkdir -p "$TEST_DIR/bin" "$PROVIDERS_DIR"; cp -r "$REPO"/examples/providers/* "$PROVIDERS_DIR/"; : >"$TEST_DIR/requests"
    printf '#!/bin/sh\ncat >/dev/null; echo asked >>"%s/requests"; echo "curl: (6) no" >&2; exit 6\n' "$TEST_DIR" >"$TEST_DIR/bin/curl"
    chmod +x "$TEST_DIR/bin/curl"; export PATH=$TEST_DIR/bin:$PATH
}
add_screen() { timeout 5 hyprctl output create headless $1 >/dev/null; sleep 0.5
    timeout 5 hyprctl eval "hl.monitor({output=\"$1\", mode=\"$2\", position=\"$3\", scale=${4:-1}})" >/dev/null; sleep 0.7; }
remove_screen() { timeout 5 hyprctl output remove $1 >/dev/null; sleep 0.7; }
screenshot() { timeout 10 grim -o "$1" "$SCREENSHOT_DIR/$2.png"; }

# ── the bar's commands, the keyboard, and where it is ──
ESC=1 TAB=15 ENTER=28 SHIFT=42 SPACE=57 UP=103 LEFT=105 RIGHT=106 DOWN=108
ostrobar() { timeout "${COMMAND_TIMEOUT:-20}" "$BIN" "$@" 2>&1; }
# press_key CODE…: presses keys one after the other. 42+15 holds the first while pressing the second. KEY_PAUSE is the seconds between them
press_key() { local code; for code in "$@"; do case $code in *+*) ydotool key ${code%+*}:1 ${code#*+}:1 ${code#*+}:0 ${code%+*}:0 ;; *) ydotool key $code:1 $code:0 ;; esac; sleep "${KEY_PAUSE:-0.12}"; done; sleep "${KEY_REST:-0.4}"; }
# move_focus KEY: presses a key that moves the keyboard, after record_focus, and waits until it has moved. At a last stop it doesn't, so the wait is short
focus_count() { grep -acv "^said: \|^more: " "$TEST_DIR/focus"; }
move_focus() { local count_before; count_before=$(focus_count); KEY_PAUSE=0 KEY_REST=0.05 press_key "$1"; wait_until "[ \$(focus_count) -gt $count_before ] && echo moved" moved 5 >/dev/null; sleep 0.05; }
# record_focus: run it after start_bar. It writes to $TEST_DIR/focus what a screen reader is told each time the keyboard moves
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
record_focus() { move_cursor 600 600; sleep 0.5; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -f "$TEST_DIR/recording"; python3 "$REPO/tests/vm/record_focus.py" "$TEST_DIR/recording" >"$TEST_DIR/focus" 2>&1 & FOCUS_RECORDER_PID=$!; wait_until 'cat "$TEST_DIR/recording" 2>/dev/null' yes >/dev/null; sleep 0.3; }
focused() { grep -av "^said: \|^more: " "$TEST_DIR/focus" | tail -1; }
# What is said after the name of where the keyboard is
focused_description() { grep -av "^said: " "$TEST_DIR/focus" | tail -1 | grep -a "^more: " | cut -c7-; }
# What has been announced since the last time this was called
# The file is read only once, because something may be said at any moment.
take_announcements() { local taken new; taken=$(cat "$TEST_DIR/announcement-count" 2>/dev/null || echo 0); new=$(grep -a "^said: " "$TEST_DIR/focus" | tail -n +$((taken + 1)) | cut -c7-)
    [ -z "$new" ] || echo $((taken + $(wc -l <<<"$new"))) >"$TEST_DIR/announcement-count"; paste -sd';' <<<"$new"; }
# language_text KEY: one of the bar's texts in English
language_text() { python3 -c 'import json, re, sys; print(json.loads(re.search(r"^\s*\"" + sys.argv[2] + r"\": (\"(?:[^\"\\]|\\.)*\")", open(sys.argv[1]).read(), re.M)[1]))' "$REPO/languages/en.json" "$1"; }
# tab_to PATTERN: presses Tab until the keyboard is there, at most TAB_LIMIT times, and counts as a test. Use a button with Space. Press Enter in a field before typing
tab_to() { local attempts=0; until [[ "$(focused)" == $1 ]] || [ $((attempts += 1)) -gt ${TAB_LIMIT:-30} ]; do move_focus $TAB; done; [[ "$(focused)" == $1 ]] && echo "ok   to $1" || fail "to $1: $(focused)"; }
# move_focus_to TEXT [KEY]: presses KEY until the keyboard is on something with TEXT in it, and prints what that is called
move_focus_to() { local attempts=0; until focused | grep -q "$1" || [ $((attempts += 1)) -gt 30 ]; do move_focus ${2:-$DOWN}; done; focused; }
# focused_details [--state | --text]: what a screen reader is told of what has the keyboard, besides its name: see focused_details.py
focused_details() { python3 "$REPO/tests/vm/focused_details.py" "$@"; }
# names_on_screen: the names of everything that the bar shows, as a screen reader finds them, one on each line
names_on_screen() { python3 "$REPO/tests/vm/accessible_parts.py" --names; }
# is_on_screen PATTERN: prints yes or no: whether something that the bar shows has a name with PATTERN in it, for grep
is_on_screen() { names_on_screen | grep -q -- "$1" && echo yes || echo no; }
card_state() { ostrobar bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
# tab_text PILL [SECONDS]: what a screen reader is told of the pill's tab, that many seconds after the keyboard has gone to it. Esc leaves it
tab_text() { ostrobar bar focusPill "$1" >/dev/null; sleep "${2:-0.6}"; focused; press_key $ESC; }
# tab_value PILL EXPRESSION: prints a Python expression about what `ostrobar bar pills` says of the pill's (first) `tab`, which is None if there is none
tab_value() { ostrobar bar pills | python3 -c "import json, sys; tab = next((tab for tab in json.load(sys.stdin) if tab['pill'] == '$1'), None); print($2)"; }
# tab_center PILL: prints "X Y", the middle of the pill's tab. tab_center_x prints only X
tab_center() { tab_value "$1" 'round(tab["x"] + tab["width"] / 2), round(tab["y"] + tab["height"] / 2)'; }
tab_center_x() { tab_value "$1" 'round(tab["x"] + tab["width"] / 2)'; }
# is_on_bar PILL: prints 1 if the pill has a tab, and otherwise 0
is_on_bar() { ostrobar bar pills | grep -c "\"pill\":\"$1\""; }
# pills_on_bar: the ids of the pills that have a tab, in their order
pills_on_bar() { ostrobar bar pills | python3 -c 'import json, sys; print(*[tab["pill"] for tab in json.load(sys.stdin)])'; }
# scroll_wheel STEPS: turns the wheel where the pointer is. Below 0 is down
scroll_wheel() { timeout 5 ydotool mousemove --wheel -x 0 -y $1 >/dev/null; sleep 0.6; }
# indicator_count: how many volume or brightness indicators are on the screens
indicator_count() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-indicator'; }
# config_value KEY: prints what the user's config has for KEY
config_value() { python3 - "$CONFIG" "$1" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2])))
P
}

# ── the end ──
# Warnings that don't mean that anything is wrong, as patterns for grep -E. A test gives those of its own to finish.
EXPECTED_WARNINGS=(
    'Gdk-WARNING .*gdk_frame_timings_'      # GTK, about the made-up screens of a virtual machine
    'taker: the receiver "giver\.stolen"'   # taker asks for another pill's name, to be refused
)
# bar_warnings: the warnings, errors and panics of every bar that the test has started, also those that a pill or GTK wrote
bar_warnings() { cat "$EARLIER_LOGS" "$BAR_LOG" 2>/dev/null | grep -aE '^(warn|error): |panicked at|-(WARNING|CRITICAL|ERROR) \*\*|^Traceback' |
    sed -E 's/^(\([^:)]*):[0-9]+\)/\1)/; s/ \*\*: [0-9:.]+: / **: /' | sort -u; }   # without process ids and times, so that each is there once
# finish [PATTERN…]: the last line of every test. Each warning in the bar's log that isn't expected is a failure. A text that is in no language
# is one of them. It prints "N failed", and ends the script with an error if anything has failed.
finish() {
    local pattern warning warnings; warnings=$(bar_warnings)
    # Without a line in the form that the bar writes, the search for warnings would find nothing, whatever had happened.
    cat "$EARLIER_LOGS" "$BAR_LOG" 2>/dev/null | grep -aqE '^info: .*: started$' || fail "the bar's log has no line that says that a pill has started, so its warnings can't be found either"
    for pattern in "${EXPECTED_WARNINGS[@]}" "$@"; do warnings=$(grep -avE -- "$pattern" <<<"$warnings"); done
    while IFS= read -r warning; do [ -z "$warning" ] || fail "the bar's log has a warning that the test doesn't expect: ${warning:0:300}"; done <<<"$warnings"
    for pattern in "$@"; do bar_warnings | grep -aqE -- "$pattern" || echo "     expected in the log, but not there: $pattern"; done
    echo "$FAILED_COUNT failed"; exit $((FAILED_COUNT > 0))
}
# at_end COMMANDS: what a test has to put back when it ends. The bar has been stopped by then. What the test has started, and its folder, are taken
# care of anyway.
at_end() { AT_END=$1; }
# own_pids: the process id of everything that this test has started and that is still running
own_pids() {
    local pid
    for pid in $({ grep -lszxF "OSTROBAR_TEST_DIR=$TEST_DIR" /proc/[0-9]*/environ | cut -d/ -f3; pgrep -P $$; } | sort -un); do
        [ "$pid" = $$ ] || [ "$pid" = $BASHPID ] || [ "$(running_count "$pid")" = 0 ] || echo "$pid"
    done
}
# end_test: runs when the test ends, whether by finish, by an error or by a signal. A process that can't be stopped is a failure.
end_test() {
    local status=$? pids; trap - EXIT; stop_bar; eval "$AT_END"
    pids=$(own_pids); [ -z "$pids" ] || kill $pids 2>/dev/null
    for _ in {1..30}; do pids=$(own_pids); [ -n "$pids" ] || break; sleep 0.1; done
    if [ -n "$pids" ]; then
        echo "FAIL still running after the test:"; ps -o pid=,args= -p "$(paste -sd, <<<"$pids")" | cut -c1-200; kill -9 $pids 2>/dev/null; status=1
    fi
    rm -rf "${TEST_DIR:?}"; exit $status
}
trap end_test EXIT; trap 'exit 129' HUP; trap 'exit 130' INT; trap 'exit 143' TERM   # `timeout` sends TERM
