#!/bin/bash
# languagestart_test.sh: a pill's words are there as the bar starts (elements/Language.qml reads the pills'
# language files when it's made, not on their loaded signal, which comes after the pills asked).
# Restarts the bar and checks the log has no key the bar couldn't find: once, the pills' keys were
# all asked for before their files were read, each shown as a bare key for a moment. Also says what
# a key that really isn't in a pill's en.json is (devtools/language-check.py lists those too). And no
# binding loop as it starts: a Config binding was the first to touch L, which was then made inside
# it (its files read, what the binding read changed): a loop on Config's runningOn.
# Exit 1 on a failure. Run where the bar runs (the test VM).
. "$(dirname "$0")/lib.sh"
restart >/dev/null 2>&1
sleep 5
missing=$(log | grep "text: \".*\" isn't in" | sed 's/.*text: //')
if [ -n "$missing" ]; then
    echo "FAIL keys not found while the bar started:"
    echo "$missing" | sed 's/^/      /'
    exit 1
fi
echo "ok   every key found as the bar started"
loops=$(log | grep "Binding loop detected" | sed 's/.*detected/detected/' | sort -u)
if [ -n "$loops" ]; then
    echo "FAIL binding loops while the bar started:"
    echo "$loops" | sed 's/^/      /'
    exit 1
fi
echo "ok   no binding loop as the bar started"
