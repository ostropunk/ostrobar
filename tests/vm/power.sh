# bash tests/vm/power.sh: each action, with a stand-in for systemctl: nothing is suspended or shut down.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir "$T/bin"; : >"$T/did"
printf '#!/bin/sh\ncase "$*" in suspend|hibernate|reboot|poweroff) echo "$*" >>"%s/did" ;; *) exec /usr/bin/systemctl "$@" ;; esac\n' "$T" >"$T/bin/systemctl"; chmod +x "$T/bin/systemctl"; export PATH=$T/bin:$PATH
did() { sleep 0.6; paste -sd';' "$T/did"; : >"$T/did"; }
card() { point 600 600; sleep 0.3; click 25 17; sleep 0.8; }
config <<<"{ \"bar\": { \"left\": [{ \"power\": { \"lock\": \"false || echo locked >>$T/did\" } }] }, \"hoverPeek\": true }"
listen; begin

echo "== at once"
card; shot Virtual-1 power; ok "in words" "$(on)" "button: Lock"
key $SPACE; ok "lock" "$(did) $(open)" "locked "
card; reach Suspend >/dev/null; key $SPACE; ok "suspend" "$(did) $(open)" "suspend "

echo "== twice"
for one in Hibernate:hibernate Restart:reboot "Shut down:poweroff"; do
    card; reach "${one%:*}" >/dev/null; key $SPACE; ok "${one%:*}: once does nothing" "$(did)" ""; ok "and says so" "$(on)" "button: ${one%:*}: click again"
    [ "$one" = Restart:reboot ] && shot Virtual-1 power-again; key $SPACE; ok "twice does" "$(did) $(open)" "${one#*:} "
done
card; reach Restart >/dev/null; key $SPACE; reach "Shut down" >/dev/null; key $SPACE; ok "one after the other isn't twice" "$(did)" ""; key $ESC
card; reach "Shut down" >/dev/null; ok "closed: from the start" "$(on)" "button: Shut down"; key $SPACE; sleep 5.2; ok "too late" "$(on)" "button: Shut down"; key $SPACE; ok "counts as the first" "$(did)" ""
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
