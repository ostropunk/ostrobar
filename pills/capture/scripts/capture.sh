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
#   capture.sh replay start [seconds] none|desktop|both [folder] [screen|portal]
#   capture.sh replay stop | toggle [seconds] none|desktop|both [folder] [screen|portal]
#   capture.sh replay save [seconds]
#       a replay buffer: gpu-screen-recorder keeps the last seconds (default 30) of the focused monitor
#       in memory, as the user unit ostrobar-replay ($XDG_RUNTIME_DIR/ostrobar-replay.json while it
#       runs); save writes them (or the last N) into the folder (default: Videos) and notifies: Open ·
#       Open folder. It reads the screen directly (the bar is in it), or with portal goes through the
#       screen picker, which leaves out what's kept out of captures.
#   capture.sh stream start none|desktop|both [kbps] [screen|portal]
#   capture.sh stream stop | toggle none|desktop|both [kbps] [screen|portal]
#       live: the focused monitor (portal: what the screen picker gives, which leaves out what's kept
#       out of captures) to the RTMP address kept in the keyring (secret-tool: service
#       ostrobar-stream; scripts/setup.py asks for it), at kbps (default 6000), as the user unit
#       ostrobar-stream ($XDG_RUNTIME_DIR/ostrobar-stream.json while it runs).
#
# The words come from the environment (the bar passes them in its language), English otherwise:
# OB_SAVED, OB_EDIT, OB_FOLDER, OB_OPEN, OB_RECORDED, OB_REC_FAILED, OB_SHOT_FAILED, OB_NO_SAVE,
# OB_REPLAY_SAVED, OB_REPLAY_FAILED, OB_REPLAY_OFF, OB_STREAM_FAILED, OB_STREAM_UNSET.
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

# a path as it stands inside a JSON string (a folder may have a quote or a backslash in its name)
esc() { printf '%s' "$1" | sed 's/[\\"]/\\&/g'; }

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
        printf '{"file": "%s", "started": %s, "run": "%s"}\n' "$(esc "$f")" "$t0" "$id" > "$state"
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
        printf '{"file": "%s", "started": %s, "portal": true, "run": "%s"}\n' "$(esc "$f")" "$(date +%s%3N)" "$id" > "$state"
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

# ── the replay buffer and live streaming: the focused monitor read directly, each its own user unit ──
rt=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
runit=ostrobar-replay rsock=$rt/ostrobar-replay.sock rstate=$rt/ostrobar-replay.json
sunit=ostrobar-stream sstate=$rt/ostrobar-stream.json
active() { systemctl --user is-active --quiet "$1"; }
focused_monitor() { hyprctl monitors -j | jq -r '.[] | select(.focused) | .name'; }
audio_args() {     # none|desktop|both → gpu-screen-recorder's -a
    case $1 in
        desktop) printf '%s\n' -a default_output ;;
        both)    printf '%s\n' -a "default_output|default_input" ;;
    esac
}
# started as unit $1 (its state $2, the rest the recorder's arguments); a failure within a moment
# (no encoder, no monitor, the address refused) says why with title $3, and the state goes
start_unit() {
    u=$1 st=$2 title=$3; shift 3
    systemctl --user reset-failed "$u" 2>/dev/null
    t0=$(date +%s%3N)
    systemd-run --user --quiet --collect --unit="$u" --description="ostrobar $u" \
        gpu-screen-recorder "$@" -f 60 -fallback-cpu-encoding yes || exit 1
    id=$(systemctl --user show -p InvocationID --value "$u")
    printf '{"started": %s, "run": "%s"%s}\n' "$t0" "$id" "$EXTRA" > "$st"
    for _ in 1 2 3 4 5 6 7 8; do active "$u" || break; sleep 0.25; done
    if ! active "$u"; then
        rm -f "$st"
        notify-send -a ostrobar -u critical "$title" "$(rec_error _SYSTEMD_INVOCATION_ID="$id")"
        exit 1
    fi
}

replay_start() {
    secs=${1:-30} audio=$2
    dir=${3:-$(xdg-user-dir VIDEOS 2>/dev/null || echo "$HOME/Videos")}
    how=${4:-screen}
    case $secs in ''|*[!0-9]*) secs=30 ;; esac
    active "$runit" && exit 0
    writable "$dir" videoFolder "${OB_REPLAY_FAILED:-The replay couldn't be saved}"
    if [ "$how" = portal ]; then
        # through the screen picker, as a stream: what's kept out of captures stays out of the replays
        # (asked once, the choice reused); on once the picture flows, a cancelled pick: nothing
        systemctl --user reset-failed "$runit" 2>/dev/null
        # shellcheck disable=SC2046
        systemd-run --user --quiet --collect --unit="$runit" --description="ostrobar $runit" \
            gpu-screen-recorder -w portal -restore-portal-session yes -r "$secs" -replay-storage ram -c mp4 -o "$dir" \
            -ipc "$rsock" $(audio_args "$audio") -f 60 -fallback-cpu-encoding yes || exit 1
        id=$(systemctl --user show -p InvocationID --value "$runit")
        picture_flows "$runit" "$id" || exit 0
        printf '{"started": %s, "run": "%s", "seconds": %s, "portal": true, "folder": "%s"}\n' "$(date +%s%3N)" "$id" "$secs" "$(esc "$dir")" > "$rstate"
        return
    fi
    mon=$(focused_monitor)
    # shellcheck disable=SC2046
    EXTRA=", \"seconds\": $secs, \"screen\": \"$mon\", \"folder\": \"$(esc "$dir")\"" \
        start_unit "$runit" "$rstate" "${OB_REC_FAILED:-The recording failed}" \
        -w "$mon" -r "$secs" -replay-storage ram -c mp4 -o "$dir" -ipc "$rsock" $(audio_args "$audio")
}
replay_stop() {
    rm -f "$rstate"
    active "$runit" || exit 0
    systemctl --user kill --signal=INT "$runit"     # in replay mode: ends without saving
    for _ in $(seq 25); do active "$runit" || break; sleep 0.2; done
    active "$runit" && systemctl --user kill --signal=KILL "$runit"
    return 0
}
replay_save() {
    if ! active "$runit"; then
        notify-send -a ostrobar "${OB_REPLAY_FAILED:-The replay couldn't be saved}" "${OB_REPLAY_OFF:-The replay buffer isn't on}"
        exit 1
    fi
    f=$(gsr-cli -ipc "$rsock" save-replay ${1:+"$1"} 2>/dev/null | tail -1)
    if [ -s "$f" ]; then
        a=$(notify_wait video-x-generic "${OB_REPLAY_SAVED:-Replay saved}" "${f##*/}" "open=${OB_OPEN:-Open}" "folder=${OB_FOLDER:-Open folder}")
        case $a in
            open)   xdg-open "$f" ;;
            folder) xdg-open "${f%/*}" ;;
        esac
    else
        notify-send -a ostrobar -u critical "${OB_REPLAY_FAILED:-The replay couldn't be saved}" "$(rec_error -u "$runit" -n 20)"
    fi
}

# the recorder of unit $1 (InvocationID $2) waits at the screen picker: true once the picture flows,
# false if the pick was cancelled (the recorder ends then). Its log followed, not polled.
picture_flows() {
    fifo=$(mktemp -u "${XDG_RUNTIME_DIR:-/tmp}/ostrobar-wait.XXXXXX") && mkfifo "$fifo" || return 1
    journalctl --user -f -n all -o cat _SYSTEMD_INVOCATION_ID="$2" > "$fifo" 2>/dev/null & follow=$!
    ( while active "$1" && kill -0 "$follow" 2>/dev/null; do sleep 1; done; kill "$follow" 2>/dev/null ) &
    grep -q -m1 'new state: "streaming"' < "$fifo"; flows=$?
    kill "$follow" 2>/dev/null; rm -f "$fifo"
    [ "$flows" = 0 ] && active "$1"
}

stream_start() {
    audio=$1 kbps=${2:-6000} how=${3:-screen}
    case $kbps in ''|*[!0-9]*) kbps=6000 ;; esac
    active "$sunit" && exit 0
    # (you asked for it: a locked keyring may ask to unlock, for two minutes)
    url=$(python3 -I "${self%/pills/capture/scripts/*}/elements/scripts/secretservice.py" get ostrobar-stream default 120 2>/dev/null)
    if [ -z "$url" ]; then
        notify-send -a ostrobar "${OB_STREAM_FAILED:-The stream couldn't start}" \
            "${OB_STREAM_UNSET:-No address to stream to yet: python3 ~/.config/quickshell/ostrobar/pills/capture/scripts/setup.py}"
        exit 1
    fi
    # (the address holds the stream key: in the recorder's arguments, which other users of this
    # computer could read in its process list; a desktop of one person's is the case this is for)
    if [ "$how" != portal ]; then
        mon=$(focused_monitor)
        # shellcheck disable=SC2046
        EXTRA=", \"screen\": \"$mon\"" start_unit "$sunit" "$sstate" "${OB_STREAM_FAILED:-The stream couldn't start}" \
            -w "$mon" -c flv -bm cbr -q "$kbps" -o "$url" $(audio_args "$audio")
        return
    fi
    # through the screen picker (Hyprland's portal): what's kept out of captures stays out of the stream
    # (the bar, its notifications: config "captures", with the capture plugin). The picker asks once:
    # later starts reuse the choice (a screen, a window, a region). Live once the picture flows; a
    # cancelled pick ends it quietly.
    systemctl --user reset-failed "$sunit" 2>/dev/null
    # shellcheck disable=SC2046
    systemd-run --user --quiet --collect --unit="$sunit" --description="ostrobar $sunit" \
        gpu-screen-recorder -w portal -restore-portal-session yes -c flv -bm cbr -q "$kbps" -o "$url" \
        $(audio_args "$audio") -f 60 -fallback-cpu-encoding yes || exit 1
    id=$(systemctl --user show -p InvocationID --value "$sunit")
    picture_flows "$sunit" "$id" || exit 0
    printf '{"started": %s, "run": "%s", "portal": true}\n' "$(date +%s%3N)" "$id" > "$sstate"
    # (the address refused, the connection gone at once: said, as for the screen read directly)
    for _ in 1 2 3 4 5 6 7 8; do active "$sunit" || break; sleep 0.25; done
    if ! active "$sunit"; then
        rm -f "$sstate"
        notify-send -a ostrobar -u critical "${OB_STREAM_FAILED:-The stream couldn't start}" "$(rec_error _SYSTEMD_INVOCATION_ID="$id")"
        exit 1
    fi
}
stream_stop() {
    rm -f "$sstate"
    active "$sunit" || exit 0
    systemctl --user kill --signal=INT "$sunit"
    for _ in $(seq 25); do active "$sunit" || break; sleep 0.2; done
    active "$sunit" && systemctl --user kill --signal=KILL "$sunit"
    return 0
}

case $1 in
    shot) shift; shot "$@" ;;
    replay)
        case $2 in
            start)  shift 2; replay_start "$@" ;;
            stop)   replay_stop ;;
            toggle) shift 2; if active "$runit"; then replay_stop; else replay_start "$@"; fi ;;
            save)   shift 2; replay_save "$@" ;;
            *) exit 2 ;;
        esac ;;
    stream)
        case $2 in
            start)  shift 2; stream_start "$@" ;;
            stop)   stream_stop ;;
            toggle) shift 2; if active "$sunit"; then stream_stop; else stream_start "$@"; fi ;;
            *) exit 2 ;;
        esac ;;
    rec)
        case $2 in
            start)  shift 2; rec_start "$@" ;;
            stop)   rec_stop ;;
            toggle) shift 2; if recording; then rec_stop; else rec_start "$@"; fi ;;
            *) exit 2 ;;
        esac ;;
    *) awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$self"; exit 2 ;;
esac
