#!/bin/sh
# Restart the bar (commands/restart.sh; the bar itself after an update reached it, config "reload"):
#   restart.sh [--after SECONDS]   (--after: wait first, so files still being written are all there; one
#                                   restart at a time: a second one while the first waits is dropped)
# Stop this ostrobar (and what it started), then start it again through Hyprland, so it
# has Hyprland's environment (QT_QPA_PLATFORMTHEME …) as at login. Not `qs kill`: Quickshell can crash
# while exiting, and its crash handler then starts the default config instead of this one.
# A bar is "this one" when its config resolves to this folder's shell.qml (~/.config/quickshell/ostrobar
# and the dotfiles folder it links to are the same bar). It's started again with the path it had:
# the bar's state (notifications, settings) is kept per path.
here=$(readlink -f "$(dirname "$0")/../../shell.qml")
if [ "$1" = --after ]; then
    exec 9>"${XDG_RUNTIME_DIR:-/tmp}/ostrobar-restart.lock"
    flock -n 9 || exit 0
    sleep "$2"
fi
path=""
for pair in $(qs list --all 2>/dev/null | awk '/Process ID/ { p = $3 } /Config path/ { print p "=" $3 }'); do
    pid=${pair%%=*}; conf=${pair#*=}
    [ "$(readlink -f "$conf")" = "$here" ] || continue
    path=${path:-$(dirname "$conf")}
    pkill -9 -P "$pid" 2>/dev/null
    kill -9 "$pid" 2>/dev/null
done
# none running: the usual path, as hyprland.lua starts it
[ -n "$path" ] || path="$HOME/.config/quickshell/ostrobar"
sleep 1
hyprctl eval "hl.exec_cmd(\"qs -p $path\")" >/dev/null && echo "ostrobar restarted ($path)"
