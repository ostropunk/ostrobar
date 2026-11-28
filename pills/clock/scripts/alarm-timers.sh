#!/bin/sh
# Keeps one systemd user timer per pending alarm, so alarms ring even when the bar is down,
# hung or restarting. Alarm.qml runs this whenever its list changes:
#   alarm-timers.sh <bar dir> <rang file> [<id> <due, epoch s> <text>] ...
# A timer is named ostrobar-alarm-<id>-<due>: a new time = a new timer, the old one is stopped.
# It runs alarm-fire.sh, which asks the bar to ring and rings by itself if the bar doesn't answer.
# Transient units: gone after a reboot/logout; the bar makes them again when it starts.
# List them: systemctl --user list-timers 'ostrobar-alarm-*'
bar=$1; rang=$2; shift 2
fire=$(dirname "$0")/alarm-fire.sh
now=$(date +%s)

names() { while [ $# -ge 3 ]; do printf ' ostrobar-alarm-%s-%s.timer ' "$1" "$2"; shift 3; done; }
want="$(names "$@") "      # $( ) drops the last name's trailing space

# stop the timers of alarms that were removed, switched off, rang or moved
for u in $(systemctl --user list-units --all --plain --no-legend 'ostrobar-alarm-*.timer' | awk '{ print $1 }'); do
    case "$want" in *" $u "*) ;; *) systemctl --user stop "$u" ;; esac
done

# start the missing ones (a time already past is the bar's to handle)
while [ $# -ge 3 ]; do
    id=$1; due=$2; text=$3; shift 3
    case "$id$due" in *[!0-9a-z]*) echo "alarm-timers: bad id/due: $id $due" >&2; continue ;; esac
    unit=ostrobar-alarm-$id-$due
    [ "$due" -gt "$now" ] || continue
    systemctl --user is-active --quiet "$unit.timer" && continue
    systemctl --user reset-failed "$unit.service" 2>/dev/null
    systemd-run --user --quiet --collect --unit="$unit" --description="ostrobar alarm: $text" \
        --on-calendar="$(date -d "@$due" '+%Y-%m-%d %H:%M:%S')" --timer-property=AccuracySec=1s \
        /bin/sh "$fire" "$bar" "$rang" alarm "$id" "$due" "$text"
done
exit 0
