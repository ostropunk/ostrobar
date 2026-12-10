#!/usr/bin/env bash
# The mail pill gives up on a mail.py that keeps dying: 40 quick tries (mail.py started at most 5
# times), then one a minute or less often, not one every 4 s for as long as the bar runs; opening its
# card tries again at once. mail.py is made to exit at start (a line put at its top, taken out after),
# and each start is counted. Where the bar runs with the mail pill and an account (the VM).
#     tests/mailretry_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"mail"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the mail pill isn't on the bar"; exit 0; }
[ -f "${XDG_CONFIG_HOME:-$HOME/.config}/aerc/accounts.conf" ] || { echo "skip: no mail account"; exit 0; }
py="$SHELL_DIR/pills/mail/scripts/mail.py"; starts=$(mktemp); cp "$py" "$starts.py"
put_back() {
    cp "$starts.py" "$py"; rm -f "$starts" "$starts.py"
    [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null
    restart >/dev/null 2>&1          # (mail.py back as it was, the pill connected again)
}
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

# mail.py that says it started and exits; the bar restarted without one running
python3 -I - "$py" "$starts" <<'EOF'
import sys
p, log = sys.argv[1], sys.argv[2]
s = open(p).read()
first = s.index("\nimport ")
s = s[:first] + f"\nimport sys as _s; open({log!r}, 'a').write('start\\n'); _s.exit(1)" + s[first:]
open(p, "w").write(s)
EOF
pkill -f "pills/mail/scripts/mail.py" ; rm -f "${XDG_RUNTIME_DIR:-/nonexistent}/ostrobar-mail.sock"
restart >/dev/null 2>&1
: > "$starts"
sleep 90
n=$(wc -l < "$starts")
[ "$n" -le 7 ]; check "a dying mail.py started $n times in 90 s (at most 7: 5 quick, then one a minute)" $?

# the card opened while it has given up: a try at once
before=$(wc -l < "$starts")
ipc bar navTo mail >/dev/null; ipc bar navKey enter >/dev/null
sleep 2
after=$(wc -l < "$starts")
[ "$after" -gt "$before" ]; check "opening the card tries again at once ($before → $after)" $?
ipc bar navKey esc >/dev/null
exit $bad
