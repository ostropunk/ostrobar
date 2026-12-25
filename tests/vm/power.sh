# bash tests/vm/power.sh: each action, with a stand-in for systemctl: nothing is suspended or shut down.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/did"
printf '#!/bin/sh\ncase "$*" in suspend|hibernate|reboot|poweroff) echo "$*" >>"%s/did" ;; *) exec /usr/bin/systemctl "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/systemctl"; chmod +x "$TEST_DIR/bin/systemctl"; export PATH=$TEST_DIR/bin:$PATH
take_actions() { sleep 0.6; paste -sd';' "$TEST_DIR/did"; : >"$TEST_DIR/did"; }
open_power_card() { move_cursor 600 600; sleep 0.3; click 25 17; sleep 0.8; }
write_config <<<"{ \"bar\": { \"left\": [{ \"power\": { \"lock\": \"false || echo locked >>$TEST_DIR/did\" } }] }, \"hoverPeek\": true }"
record_focus; start_bar

echo "== at once"
open_power_card; screenshot Virtual-1 power; expect "the card opens with the keyboard on Lock" "$(focused)" "button: Lock"
press_key $SPACE; expect "Lock runs the lock command once, and the card closes" "$(take_actions) $(card_state)" "locked "
open_power_card; move_focus_to Suspend >/dev/null; press_key $SPACE; expect "Suspend suspends at once, and the card closes" "$(take_actions) $(card_state)" "suspend "

echo "== twice"
for action in Hibernate:hibernate Restart:reboot "Shut down:poweroff"; do
    open_power_card; move_focus_to "${action%:*}" >/dev/null; press_key $SPACE; expect "${action%:*}: once does nothing" "$(take_actions)" ""; expect "and says so" "$(focused)" "button: ${action%:*}: click again"
    [ "$action" = Restart:reboot ] && screenshot Virtual-1 power-again; press_key $SPACE; expect "a second press on ${action%:*} does it, and the card closes" "$(take_actions) $(card_state)" "${action#*:} "
done
open_power_card; move_focus_to Restart >/dev/null; press_key $SPACE; move_focus_to "Shut down" >/dev/null; press_key $SPACE; expect "one after the other isn't twice" "$(take_actions)" ""; press_key $ESC
open_power_card; move_focus_to "Shut down" >/dev/null; expect "closed: from the start" "$(focused)" "button: Shut down"; press_key $SPACE; sleep 5.2; expect "after five seconds the button no longer asks for a second press" "$(focused)" "button: Shut down"; press_key $SPACE; expect "counts as the first" "$(take_actions)" ""
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
