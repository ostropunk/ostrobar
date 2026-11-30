#!/bin/sh
# Screenshots and screen recordings for ostrobar's capture pill (and the Print keybinds):
#
#   capture.sh shot area|window|screen [folder]
#       hyprshot (area: the screen frozen while you pick; window: click one; screen: the focused
#       monitor) → saved in the folder (default: Pictures/Screenshots), copied to the clipboard, a
#       notification with the picture: Edit (satty, if installed) · Open folder.
#   capture.sh rec start area|screen|portal none|desktop|both [folder]
#   capture.sh rec stop
#   capture.sh rec toggle area|screen|portal none|desktop|both [folder]
#       gpu-screen-recorder (60 fps; sound: none, what you hear, or that and the microphone mixed) →
#       folder (default: Videos). area and screen read the screen directly; portal asks the system's
#       screen picker (a screen, a window, a region…) and records through the compositor, so layers
#       kept out of captures (no_screen_share) stay out. The recording starts after the pick. It runs as the user unit ostrobar-recording, so a bar restart doesn't
#       end it. While it runs, $XDG_RUNTIME_DIR/ostrobar-recording.json says what and since when (the
#       pill shows it); stop ends it cleanly (SIGINT) and notifies: Open · Open folder.
#
# The words come from the environment (the bar passes them in its language), English otherwise:
# OB_SAVED, OB_EDIT, OB_FOLDER, OB_OPEN, OB_RECORDED, OB_REC_FAILED.
self=$(readlink -f "$0")
state=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording.json
last=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot
unit=ostrobar-recording
sock=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording.sock

stamp() { date +%Y-%m-%d_%H-%M-%S; }
notify_wait() {    # icon title body action [action] → the action picked ("" if closed)
    icon=$1 title=$2 body=$3
    if [ -n "$5" ]; then
        notify-send -a ostrobar -i "$icon" -A "$4" -A "$5" "$title" "$body" 2>/dev/null
    else
        notify-send -a ostrobar -i "$icon" -A "$4" "$title" "$body" 2>/dev/null
    fi
}

shot() {
    mode=$1
    dir=${2:-$(xdg-user-dir PICTURES 2>/dev/null || echo "$HOME/Pictures")/Screenshots}
    mkdir -p "$dir" "${last%/*}"
    f="$dir/$(stamp).png"
    case $mode in
        area)   set -- -z -m region ;;
        window) set -- -m window ;;
        *)      set -- -m active -m output ;;
    esac
    hyprshot -s --raw "$@" > "$f.part" 2>/dev/null
    if [ ! -s "$f.part" ]; then rm -f "$f.part"; exit 0; fi     # Esc while picking: nothing
    mv "$f.part" "$f"
    printf '%s\n' "$f" > "$last"
    wl-copy -t image/png < "$f"
    if command -v satty >/dev/null; then
        a=$(notify_wait "$f" "${OB_SAVED:-Screenshot saved}" "${f##*/}" "edit=${OB_EDIT:-Edit}" "folder=${OB_FOLDER:-Open folder}")
    else
        a=$(notify_wait "$f" "${OB_SAVED:-Screenshot saved}" "${f##*/}" "folder=${OB_FOLDER:-Open folder}")
    fi
    case $a in
        edit)   satty --filename "$f" --output-filename "$f" --copy-command wl-copy --early-exit ;;
        folder) xdg-open "$dir" ;;
    esac
}

recording() { systemctl --user is-active --quiet "$unit"; }

rec_start() {
    mode=$1 audio=$2
    dir=${3:-$(xdg-user-dir VIDEOS 2>/dev/null || echo "$HOME/Videos")}
    recording && exit 0
    mkdir -p "$dir"
    f="$dir/$(stamp).mp4"
    if [ "$mode" = portal ]; then
        # gpu-screen-recorder waits in replay mode (nothing kept) while you pick; the file is started
        # once the picture flows and the picker has faded, so the picker isn't in it
        set -- -w portal -restore-portal-session yes -r 5 -ro "$dir" -c mp4 -ipc "$sock"
    elif [ "$mode" = area ]; then
        g=$(slurp -d 2>/dev/null) || exit 0                       # "X,Y WxH"; Esc: nothing
        x=${g%%,*}; rest=${g#*,}; y=${rest%% *}; wh=${rest#* }
        set -- -w region -region "$wh+$x+$y"
    else
        mon=$(hyprctl monitors -j | jq -r '.[] | select(.focused) | .name')
        set -- -w "$mon"
    fi
    case $audio in
        desktop) set -- "$@" -a default_output ;;
        both)    set -- "$@" -a "default_output|default_input" ;;
    esac
    systemctl --user reset-failed "$unit" 2>/dev/null
    if [ "$mode" != portal ]; then
        systemd-run --user --quiet --collect --unit="$unit" --description="ostrobar screen recording" \
            gpu-screen-recorder "$@" -f 60 -o "$f" || exit 1
        printf '{"file": "%s", "started": %s}\n' "$f" "$(date +%s%3N)" > "$state"
        return
    fi
    systemd-run --user --quiet --collect --unit="$unit" --description="ostrobar screen recording" \
        gpu-screen-recorder "$@" -f 60 -o "$dir" || exit 1
    id=$(systemctl --user show -p InvocationID --value "$unit")
    until journalctl --user -o cat _SYSTEMD_INVOCATION_ID="$id" | grep -q 'new state: "streaming"'; do
        recording || exit 0                                       # Cancel in the picker: nothing
        sleep 0.1
    done
    sleep 0.5
    if gsr-cli -ipc "$sock" start-replay-recording >/dev/null; then
        printf '{"file": "%s", "started": %s, "portal": true}\n' "$f" "$(date +%s%3N)" > "$state"
    else
        systemctl --user kill --signal=INT "$unit"
        notify-send -a ostrobar -u critical "${OB_REC_FAILED:-The recording failed}" "gsr-cli start-replay-recording"
    fi
}

rec_stop() {
    if recording && [ ! -e "$state" ]; then     # still at the screen picker: it doesn't hear SIGINT
        systemctl --user kill --signal=KILL "$unit"      # then, and nothing's recorded yet to save
        pkill -n -f '^hyprland-share-picker' 2>/dev/null   # its picker (Hyprland's: the newest) stays up
        exit 0
    fi
    f=$(jq -r '.file // empty' "$state" 2>/dev/null)
    if recording && [ "$(jq -r '.portal // false' "$state" 2>/dev/null)" = true ]; then
        g=$(gsr-cli -ipc "$sock" stop-replay-recording 2>/dev/null)   # waits until it's written
        [ -s "$g" ] && mv "$g" "$f"
    fi
    if recording; then
        systemctl --user kill --signal=INT "$unit"
        for _ in $(seq 50); do recording || break; sleep 0.2; done  # it writes the file's end
    fi
    rm -f "$state"
    [ -n "$f" ] || exit 0
    if [ -s "$f" ]; then
        a=$(notify_wait video-x-generic "${OB_RECORDED:-Recording saved}" "${f##*/}" "open=${OB_OPEN:-Open}" "folder=${OB_FOLDER:-Open folder}")
        case $a in
            open)   xdg-open "$f" ;;
            folder) xdg-open "${f%/*}" ;;
        esac
    else
        notify-send -a ostrobar -u critical "${OB_REC_FAILED:-The recording failed}" "$(journalctl --user -u "$unit" -n 3 -o cat 2>/dev/null | tail -1)"
    fi
}

case $1 in
    shot) shift; shot "$@" ;;
    rec)
        case $2 in
            start)  shift 2; rec_start "$@" ;;
            stop)   rec_stop ;;
            toggle) shift 2; if recording; then rec_stop; else rec_start "$@"; fi ;;
            *) exit 2 ;;
        esac ;;
    *) sed -n '2,20p' "$self"; exit 2 ;;
esac
