#!/bin/sh
# A command in a terminal window, for the whole bar (the launcher's terminal apps, Update, the apps'
# set-up, your config in an editor):
#
#     terminal.sh [--readable] [--class CLASS] [--title TITLE] -- COMMAND [ARG …]
#
# The terminal: $TERMINAL (the common convention; the installer sets it in hyprland.lua when a
# screen reader is chosen), else the first one installed of kitty, foot, alacritty, wezterm,
# ghostty, GNOME Console (kgx), GNOME Terminal, xfce4-terminal, konsole, xterm. Each gets the class
# (the window rules' "class") and the title its own way; a terminal that takes neither gets only the
# command. One a screen reader can read (GNOME Terminal, xfce4-terminal: GTK 3's VTE; not GNOME
# Console, whose GTK 4 VTE gives Orca nothing) comes first when Orca is running and $TERMINAL isn't
# set, and with --readable (the accessibility set-up) even over a $TERMINAL Orca can't read.
# It runs until the window closes (GNOME Terminal and xfce4-terminal: their --wait and
# --disable-server), so a caller can tell when it's done.
class="" title="" readable=""
while [ $# -gt 0 ]; do
    case "$1" in
        --readable) readable=1; shift ;;
        --class) class="$2"; shift 2 ;;
        --title) title="$2"; shift 2 ;;
        --) shift; break ;;
        *) break ;;
    esac
done
term="${TERMINAL%% *}"
reads="gnome-terminal xfce4-terminal"
if [ -n "$readable" ] && ! case " $reads " in *" ${term##*/} "*) true ;; *) false ;; esac; then
    for t in $reads; do command -v "$t" >/dev/null 2>&1 && { term=$t; break; }; done
fi
if [ -z "$term" ] || ! command -v "$term" >/dev/null 2>&1; then
    term=""
    order="kitty foot alacritty wezterm ghostty kgx gnome-terminal xfce4-terminal konsole xterm"
    pgrep -x orca >/dev/null 2>&1 && order="$reads $order"
    for t in $order; do
        command -v "$t" >/dev/null 2>&1 && { term=$t; break; }
    done
fi
[ -n "$term" ] || { echo "terminal.sh: no terminal found (set \$TERMINAL)" >&2; exit 127; }
case "${term##*/}" in
    kitty)          exec "$term" ${class:+--class "$class"} ${title:+--title "$title"} -- "$@" ;;
    foot)           exec "$term" ${class:+--app-id "$class"} ${title:+--title "$title"} -- "$@" ;;
    alacritty)      exec "$term" ${class:+--class "$class"} ${title:+--title "$title"} -e "$@" ;;
    wezterm)        exec "$term" start ${class:+--class "$class"} -- "$@" ;;
    ghostty)        exec "$term" ${title:+--title="$title"} -e "$@" ;;
    kgx)            exec "$term" ${title:+--title="$title"} -- "$@" ;;
    gnome-terminal) exec "$term" --wait ${class:+--class="$class"} ${title:+--title="$title"} -- "$@" ;;
    xfce4-terminal) exec "$term" --disable-server ${class:+--class="$class"} ${title:+--title="$title"} -x "$@" ;;
    konsole)        exec "$term" -e "$@" ;;
    xterm)          exec "$term" ${class:+-class "$class"} ${title:+-T "$title"} -e "$@" ;;
    *)              exec "$term" -e "$@" ;;
esac
