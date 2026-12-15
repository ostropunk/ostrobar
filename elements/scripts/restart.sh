#!/bin/sh
# Restart the bar (commands/restart.sh; the bar itself after an update reached it, config "reload"):
#   restart.sh [--after SECONDS] [--reason TEXT]
#                                  (--after: wait first, so files still being written are all there; one
#                                   restart at a time: a second one while the first waits is dropped)
# Stop this ostrobar (and what it started), then start it again through Hyprland, so it
# has Hyprland's environment (QT_QPA_PLATFORMTHEME …) as at login. Not `qs kill`: Quickshell can crash
# while exiting, and its crash handler then starts the default config instead of this one.
# A bar is "this one" when its config resolves to this folder's shell.qml (~/.config/quickshell/ostrobar
# and the dotfiles folder it links to are the same bar). It's started again with the path it had:
# the bar's state (notifications, settings) is kept per path.
# --reason: why, for the bar's log (elements/scripts/barlog.sh, ~/.local/state/ostrobar/restarts.log);
# without it, "command" (someone ran commands/restart.sh).
here=$(readlink -f "$(dirname "$0")/../../shell.qml")
after="" reason="command"
while [ $# -gt 0 ]; do
    case "$1" in
    --after) after=$2; shift 2 ;;
    --reason) reason=$2; shift 2 ;;
    *) shift ;;
    esac
done
if [ -n "$after" ]; then
    exec 9>"${XDG_RUNTIME_DIR:-/tmp}/ostrobar-restart.lock"
    flock -n 9 || exit 0
    sleep "$after"
fi
path="" killed=""
for pair in $(qs list --all 2>/dev/null | awk '/Process ID/ { p = $3 } /Config path/ { print p "=" $3 }'); do
    pid=${pair%%=*}; conf=${pair#*=}
    [ "$(readlink -f "$conf")" = "$here" ] || continue
    path=${path:-$(dirname "$conf")}
    [ -e "${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar/restarts.on" ] && sh "$(dirname "$0")/barlog.sh" restart "$pid" "$reason"
    pkill -9 -P "$pid" 2>/dev/null
    kill -9 "$pid" 2>/dev/null && killed="$killed $pid"
done
# none running: the usual path, as hyprland.lua starts it
[ -n "$path" ] || path="$HOME/.config/quickshell/ostrobar"
# once the old one is gone, its names on D-Bus (notifications, the tray) with it: a second at most
for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    left=""
    for pid in $killed; do kill -0 "$pid" 2>/dev/null && left=1; done
    [ -n "$left" ] || break
    sleep 0.05
done
# a bar started with developer settings in its environment (OSTROBAR_LOG_RESTARTS=1 …: the tests) keeps
# them when it restarts itself (this runs as its child)
envs=$(env | grep -E '^OSTROBAR_[A-Z_]+=[A-Za-z0-9._/-]*$' | tr '\n' ' ')
hyprctl eval "hl.exec_cmd(\"${envs:+env $envs}qs -p $path\")" >/dev/null && echo "ostrobar restarted ($path)"
