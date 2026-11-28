#!/bin/sh
# Restart the bar: stop this ostrobar (and what it started), then start it again through Hyprland, so it
# has Hyprland's environment (QT_QPA_PLATFORMTHEME …) as at login. Not `qs kill`: Quickshell can crash
# while exiting, and its crash handler then starts the default config instead of this one.
# A bar is "this one" when its config resolves to this folder's shell.qml (~/.config/quickshell/ostrobar
# and the dotfiles folder it links to are the same bar). It's started again with the path it had:
# the bar's state (notifications, settings) is kept per path.
here=$(readlink -f "$(dirname "$0")/../shell.qml")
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
