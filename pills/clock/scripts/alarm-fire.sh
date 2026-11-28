#!/bin/sh
# Run by an alarm's systemd timer (made by alarm-timers.sh) or the countdown's (Countdown.qml):
#   alarm-fire.sh <bar dir> <rang file or ""> <ipc target: alarm|timer> <id> <due, epoch s> <text>
# The bar rings it if it's running and knows it (it answers "ok"). Otherwise this rings by itself: the alarm
# sound for a minute and a notification if a notification daemon
# is there, and notes in <rang file> that it rang, so the bar, when back, moves the alarm
# on without calling it missed. Stop the sound: systemctl --user stop 'ostrobar-alarm-*.service'
# (the countdown: ostrobar-countdown.service)
bar=$1; rang=$2; target=$3; id=$4; due=$5; text=$6

answer=$(timeout 10 qs ipc -p "$bar" call "$target" fire "$id" "$due" 2>/dev/null)
[ "$answer" = ok ] && exit 0

[ -n "$rang" ] && echo "$id $due" >> "$rang"
timeout 5 notify-send -u critical -a ostrobar -i alarm-symbolic "$text" 2>/dev/null &
end=$(( $(date +%s) + 60 ))
while [ "$(date +%s)" -lt "$end" ]; do
    pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga || sleep 1.5
done
