#!/bin/sh
# The bar's start and restart log, for developers (config "logRestarts", off by default; read it with
# devtools/restarts.sh): ${XDG_STATE_HOME:-~/.local/state}/ostrobar/restarts.log, the last 500 lines,
# one event a line, tab-separated: time, event, pid, session, what.
#   barlog.sh start PID            the bar started with logging on (elements/Reloads.qml); a second start
#                                  of the same pid is a hot reload (config "reload": "hot"): "reload"
#   barlog.sh off PID              the bar started with logging off: stop logging (an "off" line, once)
#   barlog.sh restart PID REASON   elements/scripts/restart.sh is about to stop bar PID, and why (only
#                                  while logging is on: restart.sh can't read the config)
# Logging is on while restarts.on is there (written by "start", removed by "off").
# A start whose previous bar ran in this session (Hyprland's instance, else this boot) but has no
# "restart" line ended some other way: a crash, or a kill from outside. That's logged as "ended", with
# the signal and the folder of Quickshell's crash report when it wrote one (~/.cache/quickshell/crashes/:
# its handler reports from a process of its own, so the report is found by this bar's shell.qml and time).
dir="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar"
log="$dir/restarts.log"
on="$dir/restarts.on"
event=$1 pid=$2; shift 2 2>/dev/null
[ -n "$pid" ] || exit 0
case "$event" in
start) mkdir -p "$dir" && : > "$on" || exit 0 ;;
*) [ -e "$on" ] || exit 0 ;;
esac
session=${HYPRLAND_INSTANCE_SIGNATURE:-$(cat /proc/sys/kernel/random/boot_id 2>/dev/null)}
session=$(printf '%s' "$session" | tr -cd '[:alnum:]' | tail -c 12)
put() { printf '%s\t%s\t%s\t%s\t%s\n' "$(date +%Y-%m-%dT%H:%M:%S)" "$1" "$2" "$session" "$3" >> "$log"; }

case "$event" in
start)
    # the last start or restart before this one: what it was, its pid and its session
    last=$(awk -F'\t' '$2 == "start" || $2 == "reload" || $2 == "restart" || $2 == "off" { l = $2 "\t" $3 "\t" $4 "\t" $1 } END { print l }' "$log" 2>/dev/null)
    lev=$(printf '%s' "$last" | cut -f1); lpid=$(printf '%s' "$last" | cut -f2); lses=$(printf '%s' "$last" | cut -f3)
    ltime=$(printf '%s' "$last" | cut -f4)
    if [ "$lpid" = "$pid" ] && [ "$lev" != restart ]; then
        put reload "$pid" "reloaded in place"
        exit 0
    fi
    if [ "$lev" != restart ] && [ "$lev" != off ] && [ -n "$lpid" ] && [ "$lses" = "$session" ] && ! kill -0 "$lpid" 2>/dev/null; then
        why="stopped with no restart: a crash, or killed from outside"
        here=$(readlink -f "$(dirname "$0")/../../shell.qml")
        for r in $(find "${XDG_CACHE_HOME:-$HOME/.cache}/quickshell/crashes" -name report.txt -newermt "$(printf '%s' "${ltime:-1970-01-01}" | tr T ' ')" 2>/dev/null); do
            conf=$(sed -n 's/^Config Path: //p' "$r" | head -n 1)
            [ "$(readlink -f "$conf" 2>/dev/null)" = "$here" ] || continue
            sig=$(sed -n 's/^Signal: //p' "$r" | head -n 1)
            why="crashed (${sig:-signal unknown}; Quickshell's report: $(dirname "$r"))"
        done
        put ended "$lpid" "$why"
    fi
    put start "$pid" "started"
    ;;
restart)
    put restart "$pid" "${*:-restarted}"
    ;;
off)
    put off "$pid" "logging turned off"
    rm -f "$on"
    ;;
*) exit 0 ;;
esac
# keep the last 500 lines
if [ "$(wc -l < "$log")" -gt 500 ]; then
    tail -n 500 "$log" > "$log.new" && mv "$log.new" "$log"
fi
exit 0
