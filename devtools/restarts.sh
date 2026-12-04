#!/bin/sh
# The bar's starts and restarts, and why (config "logRestarts": true, or OSTROBAR_LOG_RESTARTS=1 in the
# bar's environment; elements/scripts/barlog.sh writes the log):
#   devtools/restarts.sh [N]        the last N (default 30), oldest first
#   devtools/restarts.sh --crashes  only the bars that stopped with no restart (a crash, a kill)
#   devtools/restarts.sh -f         follow it as the bar starts again
# Events: start, reload (Quickshell reloaded in place;
# in "reload": "restart" mode a restart follows), restart (with why), ended (no restart: a crash
# or a kill, with the signal and Quickshell's crash report when it wrote one), off (logging turned off).
log="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/restarts.log"
if [ ! -s "$log" ]; then
    echo "No log yet ($log)."
    echo 'Turn it on: "logRestarts": true in ~/.config/ostrobar/config.json (the bar picks it up at once).'
    exit 0
fi
[ -e "${log%.log}.on" ] || echo "(logging is off: \"logRestarts\": true turns it on)" >&2
show() { awk -F'\t' '{ t = $1; sub("T", " ", t); printf "%s  %-7s  %-8s  %s\n", t, $2, $3, $5 }'; }
case "$1" in
-f) tail -n 10 -f "$log" | show ;;
--crashes) awk -F'\t' '$2 == "ended"' "$log" | show ;;
*) tail -n "${1:-30}" "$log" | show ;;
esac
