#!/usr/bin/env bash
# IPC calls that turn something over answer the new state, with a set…(bool) and a …State read
# (docs/developing.md; `notifs dnd` has its own: dndipc_test.sh): timer toggle / setRunning / state,
# music playPause / setPlaying / playState, automations pause / setPause / pauseState, capture
# setReplay / setStream false while off (nothing started) and their …State. Where the bar runs with
# the clock, music and capture pills (the VM); each put back as it was.
#     tests/turnover_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
bad=0
is() { if [ "$2" = "$3" ]; then echo "ok   $1: $2"; else echo "FAIL $1: \"$2\", not \"$3\""; bad=1; fi; }
one_of() { local what=$1 got=$2 x; shift 2; for x in "$@"; do [ "$got" = "$x" ] && { echo "ok   $what: $got"; return; }; done; echo "FAIL $what: \"$got\", not one of: $*"; bad=1; }

# the timer (a fresh one: 1 minute, then reset)
ipc timer start 1 >/dev/null; sleep 1.5      # (paused with all its time left is "stopped")
is "timer state (started)" "$(ipc timer state)" running
is "timer toggle" "$(ipc timer toggle)" paused
is "timer setRunning false (already)" "$(ipc timer setRunning false)" paused
is "timer setRunning true" "$(ipc timer setRunning true)" running
is "timer toggle" "$(ipc timer toggle)" paused
ipc timer reset >/dev/null; sleep 0.3
is "timer state (reset)" "$(ipc timer state)" stopped

# music (whatever player there is; put back)
m=$(ipc music playState)
one_of "music playState" "$m" playing paused "no player"
if [ "$m" != "no player" ]; then
    other=$([ "$m" = playing ] && echo paused || echo playing)
    is "music playPause" "$(ipc music playPause)" "$other"; sleep 1.5
    is "music playState after" "$(ipc music playState)" "$other"
    is "music setPlaying (as it is)" "$(ipc music setPlaying $([ "$other" = playing ] && echo true || echo false))" "$other"
    is "music setPlaying back" "$(ipc music setPlaying $([ "$m" = playing ] && echo true || echo false))" "$m"; sleep 1.5
    is "music playState back" "$(ipc music playState)" "$m"
fi

# the night light's pause (none now: says so, changes nothing)
p=$(ipc automations pauseState)
one_of "automations pauseState" "$p" paused back "no night light now"
if [ "$p" = "no night light now" ]; then
    is "automations setPause true (none)" "$(ipc automations setPause true)" "no night light now"
else
    is "automations setPause (as it is)" "$(ipc automations setPause $([ "$p" = paused ] && echo true || echo false))" "$p"
    other=$([ "$p" = paused ] && echo back || echo paused)
    is "automations pause" "$(ipc automations pause)" "$other"
    is "automations pause again" "$(ipc automations pause)" "$p"
fi

# capture: off stays off, nothing started
for w in Replay Stream; do
    s=$(ipc capture "$(tr 'A-Z' 'a-z' <<<"${w:0:1}")${w:1}State")
    one_of "capture ${w,,}State" "$s" on off
    [ "$s" = off ] && is "capture set$w false (off already)" "$(ipc capture set$w false)" off
done
sleep 1
is "capture replayState after" "$(ipc capture replayState)" off
is "capture streamState after" "$(ipc capture streamState)" off
exit $bad
