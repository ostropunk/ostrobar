#!/usr/bin/env bash
# Runs the bar's tests that need a display, in a display of their own that nobody sees. Nothing is shown on your desktop.
# It needs gtk4-broadwayd, which comes with GTK 4.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v gtk4-broadwayd >/dev/null || { echo "gtk4-broadwayd is missing. It comes with GTK 4 (on Debian: libgtk-4-bin)"; exit 1; }
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 GSK_RENDERER=cairo
gtk4-broadwayd --unixsocket "$XDG_RUNTIME_DIR/http" "$BROADWAY_DISPLAY" >"$XDG_RUNTIME_DIR/log" 2>&1 &
display_pid=$!
trap 'kill "$display_pid" 2>/dev/null || true; rm -rf "${XDG_RUNTIME_DIR:?}"' EXIT
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/http" ] && break; sleep 0.1; done
kill -0 "$display_pid" 2>/dev/null || { cat "$XDG_RUNTIME_DIR/log"; exit 1; }
# GTK can only be used by one thread, so each test runs by itself.
run_tests() { cargo test --locked -p ostrobar-bar -- --ignored "$@" 2>&1; }
tests=$(run_tests --list | sed -n 's/: test$//p')
for test in $tests; do
    result=$(run_tests --exact "$test") || { echo "$result"; exit 1; }
    echo "$result" | grep "^test .*ok$"
done
# Without this, it would also succeed if there were no such tests any more.
for test in a_middle_click_counts_once_when_the_card_opens_during_it a_label_is_never_cut_and_never_makes_the_card_wider the_keyboard_stays_on_a_button_when_a_message_comes_before_it typed_text_and_its_cursor_go_to_the_new_field a_folded_out_tab_is_as_long_as_its_text_in_the_bars_font a_box_is_divided_at_a_pill_that_captures_leave_out \
    what_is_typed_is_sent_when_the_pill_takes_its_field_away a_picture_without_a_number_is_shown what_a_pill_refuses_is_put_back a_time_and_a_point_that_a_pill_refuses_are_put_back; do
    [[ "$tests" == *"$test"* ]] || { echo "the test $test is missing"; exit 1; }
done
