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
#       OB_COUNT_IN=N (the bar's count-in, seconds): before it starts (after the area or the pick),
#       $XDG_RUNTIME_DIR/ostrobar-recording-count.json says so and it waits for "go" (or "stop") in
#       the fifo ostrobar-recording-go, which the bar writes when its count is done (or cancelled)
#
# The words come from the environment (the bar passes them in its language), English otherwise:
# OB_SAVED, OB_EDIT, OB_FOLDER, OB_OPEN, OB_RECORDED, OB_REC_FAILED, OB_SHOT_FAILED, OB_NO_SAVE.
self=$(readlink -f "$0")
state=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording.json
last=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot
unit=ostrobar-recording
sock=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording.sock
counting=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording-count.json
go=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/ostrobar-recording-go

stamp() { date +%Y-%m-%d_%H-%M-%S; }
fresh_name() {   # folder extension → a file there named by the time, -2, -3 … if that's taken
    n="$1/$(stamp)"; f="$n.$2"; k=2
    while [ -e "$f" ] || [ -e "$f.part" ]; do f="$n-$k.$2"; k=$((k + 1)); done
    printf '%s' "$f"
}
notify_wait() {    # icon title body action [action] → the action picked ("" if closed)
    icon=$1 title=$2 body=$3
    if [ -n "$5" ]; then
        notify-send -a ostrobar -i "$icon" -A "$4" -A "$5" "$title" "$body" 2>/dev/null
    else
        notify-send -a ostrobar -i "$icon" -A "$4" "$title" "$body" 2>/dev/null
    fi
}

# a folder it can't save in (another user's, read-only): say so, and which setting picks another
writable() {    # folder setting title
    mkdir -p "$1" 2>/dev/null
    [ -w "$1" ] && return 0
    m=${OB_NO_SAVE:-"Can't save in %1: give the capture pill another %2 in config.json"}
    m=$(printf '%s' "$m" | awk -v a="$1" -v b="$2" '{ for (k = 1; k <= 2; k++) { i = index($0, "%" k); if (i) $0 = substr($0, 1, i - 1) (k == 1 ? a : b) substr($0, i + 2) } print }')
    notify-send -a ostrobar -u critical "$3" "$m"
    exit 1
}
rec_failed() { notify-send -a ostrobar -u critical "${OB_REC_FAILED:-The recording failed}" "$1"; }
# what gpu-screen-recorder said went wrong (its last error), or its last word
rec_error() { journalctl --user "$@" -o cat 2>/dev/null | grep -i 'error' | tail -1 | grep . || journalctl --user "$@" -n 3 -o cat 2>/dev/null | tail -1; }

shot() {
    mode=$1
    dir=${2:-$(xdg-user-dir PICTURES 2>/dev/null || echo "$HOME/Pictures")/Screenshots}
    writable "$dir" shotFolder "${OB_SHOT_FAILED:-The screenshot failed}"
    mkdir -p "${last%/*}"
    f=$(fresh_name "$dir" png)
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

# the bar's count-in (OB_COUNT_IN seconds, none without it): true once it says go, false if it's
# cancelled (or the bar never answers)
count_in() {
    n=${OB_COUNT_IN:-0}
    case $n in ''|*[!0-9]*) return 0 ;; esac
    [ "$n" -gt 0 ] || return 0
    rm -f "$go"; mkfifo "$go" || return 0
    printf '{"countIn": %s}\n' "$n" > "$counting"
    a=$(timeout $((n + 30)) head -n1 "$go" 2>/dev/null)
    rm -f "$go" "$counting"
    [ "$a" = go ]
}

rec_start() {
    mode=$1 audio=$2
    dir=${3:-$(xdg-user-dir VIDEOS 2>/dev/null || echo "$HOME/Videos")}
    recording && exit 0
    writable "$dir" videoFolder "${OB_REC_FAILED:-The recording failed}"
    f=$(fresh_name "$dir" mp4)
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
        count_in || exit 0
        t0=$(date +%s%3N)                          # (the pill's clock counts from here, not the check's end)
        systemd-run --user --quiet --collect --unit="$unit" --description="ostrobar screen recording" \
            gpu-screen-recorder "$@" -f 60 -o "$f" || exit 1
        id=$(systemctl --user show -p InvocationID --value "$unit")
        printf '{"file": "%s", "started": %s, "run": "%s"}\n' "$f" "$t0" "$id" > "$state"
        # it fails within a moment (the file, the monitor, the encoder): say why, unless a stop
        # ended it meanwhile (whoever takes the state file reports: the stop took it then)
        for _ in 1 2 3 4 5 6 7 8; do recording || break; sleep 0.2; done
        if ! recording && mv "$state" "$state.$$" 2>/dev/null; then
            rm -f "$state.$$"
            rec_failed "$(rec_error _SYSTEMD_INVOCATION_ID="$id")"
            exit 1
        fi
        return
    fi
    systemd-run --user --quiet --collect --unit="$unit" --description="ostrobar screen recording" \
        gpu-screen-recorder "$@" -f 60 -o "$dir" || exit 1
    id=$(systemctl --user show -p InvocationID --value "$unit")
    # wait for the picture to flow: follow its log (no polling while you pick); Cancel in the picker
    # ends the recorder, and with it the wait (checked once a second): then nothing
    fifo=$(mktemp -u "${XDG_RUNTIME_DIR:-/tmp}/ostrobar-rec-wait.XXXXXX") && mkfifo "$fifo" || exit 1
    journalctl --user -f -n all -o cat _SYSTEMD_INVOCATION_ID="$id" > "$fifo" 2>/dev/null & follow=$!
    ( while recording && kill -0 "$follow" 2>/dev/null; do sleep 1; done; kill "$follow" 2>/dev/null ) &
    grep -q -m1 'new state: "streaming"' < "$fifo"; flows=$?
    kill "$follow" 2>/dev/null; rm -f "$fifo"
    [ "$flows" = 0 ] && recording || exit 0
    # the count-in, once the screen is picked (cancelled: the recorder goes, nothing was kept)
    count_in || { systemctl --user kill --signal=KILL "$unit"; exit 0; }
    sleep 0.5
    if gsr-cli -ipc "$sock" start-replay-recording >/dev/null; then
        printf '{"file": "%s", "started": %s, "portal": true, "run": "%s"}\n' "$f" "$(date +%s%3N)" "$id" > "$state"
    else
        systemctl --user kill --signal=INT "$unit"
        rec_failed "$(rec_error _SYSTEMD_INVOCATION_ID="$id")"
    fi
}

rec_stop() {
    if recording && [ ! -e "$state" ]; then     # still at the screen picker: it doesn't hear SIGINT
        systemctl --user kill --signal=KILL "$unit"      # then, and nothing's recorded yet to save
        pkill -n -f '^hyprland-share-picker' 2>/dev/null   # its picker (Hyprland's: the newest) stays up
        exit 0
    fi
    # the recording's state, taken (one stop reports it, not a second one, nor the start's check)
    took="$state.$$"
    mv "$state" "$took" 2>/dev/null || exit 0
    f=$(jq -r '.file // empty' "$took" 2>/dev/null)
    run=$(jq -r '.run // empty' "$took" 2>/dev/null)
    if recording && [ "$(jq -r '.portal // false' "$took" 2>/dev/null)" = true ]; then
        g=$(gsr-cli -ipc "$sock" stop-replay-recording 2>/dev/null)   # waits until it's written
        [ -s "$g" ] && mv "$g" "$f"
    fi
    if recording; then
        systemctl --user kill --signal=INT "$unit"
        for _ in $(seq 50); do recording || break; sleep 0.2; done  # it writes the file's end
    fi
    rm -f "$took"
    [ -n "$f" ] || exit 0
    if [ -s "$f" ]; then
        a=$(notify_wait video-x-generic "${OB_RECORDED:-Recording saved}" "${f##*/}" "open=${OB_OPEN:-Open}" "folder=${OB_FOLDER:-Open folder}")
        case $a in
            open)   xdg-open "$f" ;;
            folder) xdg-open "${f%/*}" ;;
        esac
    else
        if [ -n "$run" ]; then rec_failed "$(rec_error _SYSTEMD_INVOCATION_ID="$run")"; else rec_failed "$(rec_error -u "$unit" -n 20)"; fi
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
    *) sed -n '2,22p' "$self"; exit 2 ;;
esac
