# bash tests/vm/checks-test.sh: tries the checks that the tests share, with a made-up log, screen reader and keyboard. Each check has to fail when
# it should. Unlike the tests in this folder, it needs no virtual machine: it starts no bar and presses no keys. It takes some seconds.
cd "$(dirname "${BASH_SOURCE[0]}")" || exit 1
gsettings() { :; }; busctl() { :; }   # probe.sh turns on the desktop's support for screen readers with these
unset HYPRLAND_INSTANCE_SIGNATURE   # and looks for open windows
export SCREENSHOT_DIR; SCREENSHOT_DIR=$(mktemp -d); . ./probe.sh; at_end 'rm -rf "${SCREENSHOT_DIR:?}"'
ydotool() { :; }; hyprctl() { :; }; ostrobar() { :; }; press_key() { :; }
WRONG_COUNT=0
search_command() { expect_none title "$1" <(echo "$1") <(echo "$2"); }

# must pass|fail COMMAND…: runs a check, and compares
must() {
    local wanted=$1 result=pass; shift
    FAILED_COUNT=0; "$@" >"$TEST_DIR/printed" 2>&1; [ "$FAILED_COUNT" = 0 ] || result=fail
    grep -q '^FAIL ' "$TEST_DIR/printed" && [ "$result" = pass ] && result="print FAIL and not count it"
    [ "$result" = "$wanted" ] || { echo "WRONG: this should $wanted, but it did $result: $*"; WRONG_COUNT=$((WRONG_COUNT + 1)); }
}
# must_end STATUS LAST_LINE COMMAND…: runs COMMAND, which ends the script, in a shell of its own, and compares the exit status and the last line
must_end() {
    local wanted="$1, $2" result; shift 2
    (FAILED_COUNT=${FAILED_BEFORE:-0}; "$@") >"$TEST_DIR/printed" 2>&1; result="$?, $(tail -1 "$TEST_DIR/printed")"
    [ "$result" = "$wanted" ] || { echo "WRONG: this should end with \"$wanted\", not \"$result\": $*"; sed 's/^/    /' "$TEST_DIR/printed"; WRONG_COUNT=$((WRONG_COUNT + 1)); }
}

echo "== a value"
must pass expect title 1 1; must fail expect title 1 0; must fail expect title "" 0; must fail expect title
must pass expect title "$(wait_until 'echo 1' 1 2)" 1; must fail expect title "$(wait_until 'echo 0' 1 2)" 1; must fail expect title "$(wait_until false 1 2)" 1

seq() { echo 1; }   # one try is enough here
must pass expect_soon title 'echo 1' 1; must fail expect_soon title 'echo 0' 1; must fail expect_soon title false 1
must pass expect_output_soon title 'printf "one\ntwo\n"' '^two$'; must fail expect_output_soon title 'echo one' two; must fail expect_output_soon title false two
unset -f seq

echo "== what was said"
black_box=$(language_text prompter_black_box) nobody_sees=$(language_text prompter_nobody_sees)
must pass expect title "$(said_count "$nobody_sees;$black_box" "$nobody_sees")" 1; must pass expect title "$(said_count "a;$black_box" "$black_box")" 1
must fail expect "a black box isn't taken for hidden" "$(said_count "$black_box" "$nobody_sees")" 1; must fail expect title "$(said_count "$nobody_sees" "$black_box")" 1
must fail expect "a dot is a dot" "$(said_count "ab" "a.")" 1; must fail expect title "$(said_count "" "a")" 1
must fail expect "a text that doesn't exist" "$(said_count "" "$(language_text no_such_text 2>/dev/null)")" 0

echo "== what a test leaves behind"
export -f gsettings busctl hyprctl
# ends_with LAST_COMMAND [SECONDS]: a script like a test, that leaves processes behind in the ways that have happened, and ends. It prints the exit
# status and how many of the processes are left, and what the script printed.
ends_with() {
    cat >"$TEST_DIR/script" <<S
. $PWD/probe.sh; stop_bar() { :; }
at_end 'echo put back'
sleep 61 &
lost=\$(sleep 62 >/dev/null & echo)            # its process id is known to nobody
sh -c 'sleep 63 & exec sleep 0'                 # and what started this one has ended
(while :; do sleep 0.2; done) &         # a shell without a program of its own
$1
S
    timeout ${2:-20} bash "$TEST_DIR/script" >"$TEST_DIR/script-printed" 2>&1; local status=$?
    echo "$status, $(ps -eo args= | grep -cE "^sleep 6[1-4]$|^bash $TEST_DIR/script$") left, $(grep -E '^(put back|FAIL)' "$TEST_DIR/script-printed" | paste -sd' ')"
}
must pass expect "a test that ends" "$(ends_with 'exit 0')" "0, 0 left, put back"
must pass expect "a test that ends with an error" "$(ends_with 'exit 3')" "3, 0 left, put back"
must pass expect "a test that takes too long" "$(ends_with 'sleep 64' 2)" "124, 0 left, put back"
must pass expect "a process that can't be stopped" "$(ends_with "sh -c 'trap \"\" TERM; while :; do sleep 0.2; done' & sleep 0.3")" "1, 0 left, put back FAIL still running after the test:"

echo "== processes"
sleep 60 & first_pid=$!; sleep 60 & second_pid=$!
must pass expect title "$(running_count $first_pid $second_pid)" 2; kill $first_pid; wait $first_pid 2>/dev/null
must pass expect title "$(running_count $first_pid $second_pid)" 1; kill $second_pid; wait $second_pid 2>/dev/null; must pass expect title "$(running_count $first_pid $second_pid)" 0
# This one has ended, but its parent never asks about it.
python3 -c 'import os, time
pid = os.fork()
if pid == 0: os._exit(0)
print(pid, flush=True); time.sleep(60)' >"$TEST_DIR/ended-pid" & parent_pid=$!
wait_until 'grep -c . "$TEST_DIR/ended-pid"' 1 >/dev/null; sleep 0.2; must pass expect title "$(running_count "$(cat "$TEST_DIR/ended-pid")")" 0; kill $parent_pid; wait $parent_pid 2>/dev/null

echo "== where the keyboard is"
printf '%s\n' "button: Save" "said: Saved" "more: 2 of 3" >"$TEST_DIR/focus"; TAB_LIMIT=2
must pass tab_to "button: Save"; must pass tab_to "*Sav*"; must fail tab_to "button: Cancel"; must fail tab_to "Saved"
must pass expect title "$(focused)" "button: Save"; must pass expect title "$(focused_description)" "2 of 3"
must pass expect title "$(take_announcements)" Saved; must pass expect title "$(take_announcements)" ""
names_on_screen() { printf '%s\n' "Save" "No forecast here"; }
must pass expect title "$(is_on_screen '^Save$') $(is_on_screen Cancel)" "yes no"

echo "== the end of a test"
write_log() { rm -f "$EARLIER_LOGS"; cat >"$BAR_LOG"; }
write_log <<<"info: clock: started"; must_end 0 "0 failed" finish; FAILED_BEFORE=2 must_end 1 "2 failed" finish
write_log </dev/null; must_end 1 "1 failed" finish; rm "$BAR_LOG"; must_end 1 "1 failed" finish
for line in "warn: weather: no answer" "error: no screen" "thread 'main' panicked at src/main.rs:1:1:" "(ostrobar:7): Gtk-WARNING **: 10:00:00.000: no size" \
    "(ostrobar:7): Gtk-CRITICAL **: 10:00:00.000: no widget" "Traceback (most recent call last):" "warn: \"tab.new\" isn't in languages"; do
    printf '%s\n' "info: clock: started" "$line" | write_log; must_end 1 "1 failed" finish; must_end 1 "1 failed" finish 'weather: something else'
done
printf '%s\n' "info: clock: started" "warn: weather: no answer" "warn: weather: no answer" "warn: mail: no answer" | write_log
must_end 1 "2 failed" finish; must_end 1 "1 failed" finish 'weather: no'; must_end 0 "0 failed" finish 'weather: no' 'mail: no'
printf '%s\n' "info: clock: started" "(ostrobar:7): Gtk-WARNING **: 10:00:00.000: no size" "(ostrobar:8): Gtk-WARNING **: 10:00:01.000: no size" | write_log; must_end 1 "1 failed" finish
printf '%s\n' "info: clock: started" "(ostrobar:7): Gdk-WARNING **: 10:00:00.000: gdk_frame_timings_get_refresh_interval" | write_log; must_end 0 "0 failed" finish
# A warning from a bar that has been replaced by a new one
printf '%s\n' "info: clock: started" "warn: weather: no answer" | write_log; mv "$BAR_LOG" "$EARLIER_LOGS"; echo "info: clock: started" >"$BAR_LOG"; must_end 1 "1 failed" finish

echo "== nothing found"
printf '%s\n' "hello=Hello" "bye=Bye" >"$TEST_DIR/language"; printf '%s\n' "info: Hello" >"$TEST_DIR/text"; mkdir "$TEST_DIR/folder"; echo Bye >"$TEST_DIR/folder/file"; : >"$TEST_DIR/nothing"
must pass expect_none title Bye "$TEST_DIR/language" "$TEST_DIR/text"; must fail expect_none title Hello "$TEST_DIR/language" "$TEST_DIR/text"
must fail expect_none title "Good day" "$TEST_DIR/language" "$TEST_DIR/text"; must fail expect_none title "Bye|Good day" "$TEST_DIR/language" "$TEST_DIR/text"; must fail expect_none title "Bye|Hello" "$TEST_DIR/language" "$TEST_DIR/text"
must fail expect_none title Bye "$TEST_DIR/language" "$TEST_DIR/text" "$TEST_DIR/folder"; must fail expect_none title Bye "$TEST_DIR/language" "$TEST_DIR/text" "$TEST_DIR/gone"; must fail expect_none title Bye "$TEST_DIR/language" "$TEST_DIR/nothing"
must fail expect_none title Bye "$TEST_DIR/gone" "$TEST_DIR/text"; must fail expect_none title Bye "$TEST_DIR/language"
printf 'info\0\377 Bye\n' >"$TEST_DIR/binary"; must fail expect_none title Bye "$TEST_DIR/language" "$TEST_DIR/binary"
must pass search_command Bye Hello; must fail search_command Bye Bye
zeros_are_proven() { rm -rf "$TEST_DIR/scripts"; mkdir "$TEST_DIR/scripts"; cat >"$TEST_DIR/scripts/a.sh"; python3 check_zeros.py "$TEST_DIR/scripts" >/dev/null; expect title $? 0; }
must fail zeros_are_proven <<<'expect "it'"'"'s gone" "$(grep -c Hello file)" 0'
must fail zeros_are_proven <<<'expect "gone" "$(window_count)" 0; expect "still gone" "$(wait_until window_count 0)" 0'
must fail zeros_are_proven <<<'expect "one of two" "$(grep -c Bye file) $(grep -c Hello file)" "1 0"'
must fail zeros_are_proven <<<'expect "nothing at all" "$(grep Hello file | sort -u)" ""'
must pass zeros_are_proven <<<'expect "there" "$(grep -c Hello file)" 1; expect "gone" "$(grep -c "Hello" file)" 0; expect_none "gone" Bye file file'
must pass zeros_are_proven <<<'expect "one, and then none" "$(window_count)" 1; expect "gone" "$(wait_until window_count 0) $(card_state)" "0 "'

echo "== every test"
python3 check_zeros.py . || WRONG_COUNT=$((WRONG_COUNT + 1))
for script in *.sh; do
    bash -n "$script" || WRONG_COUNT=$((WRONG_COUNT + 1))
    case $script in probe.sh | ringing.sh | checks-test.sh | orca.sh | orca-pills.sh | readme.sh) continue ;; esac   # not tests
    [[ "$(tail -1 "$script")" =~ ^finish( |$) ]] || { echo "WRONG: the last line of $script should be finish"; WRONG_COUNT=$((WRONG_COUNT + 1)); }
done

echo "$WRONG_COUNT wrong"; exit $((WRONG_COUNT > 0))
