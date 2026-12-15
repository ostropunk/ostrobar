#!/bin/sh
# The bar's own updates, through git (elements/BarUpdates.qml runs it; tests/barupdate_test.py checks it).
#
#   barupdate.sh check
#       fetches the folder's upstream branch (60 s at most; never asks for a password) and prints:
#         none                no git checkout here, or its branch follows no upstream: nothing to do
#         failed <message>    the fetch didn't work (offline, the server, …)
#         current             nothing new (commits of its own only count as nothing new)
#         behind <n> <sha>    n new commits, the newest <sha>; then what's new, a line each: the
#                             headlines of the changelog's new entries (whatsnew.py), or without any
#                             the commits' subjects, up to 5
#         changed <n> <sha>   as behind, but the folder has changes or commits of its own: it isn't
#                             updated by itself (that is for the person who made them)
#   barupdate.sh pull [--restart] [--failed TITLE]
#       the same fetch, then a fast-forward to the upstream, only that: never a merge, never over changes
#       of its own. Prints "ok" or "failed <message>". --restart: the bar starts again afterwards
#       (restart.sh). --failed: a failure is also told in a notification with this title (the bar runs
#       this detached: a restart, which the new files cause, kills what the bar started).
dir=$(cd "$(dirname "$0")/../.." && pwd)
cmd=$1; shift
restart="" failed=""
while [ $# -gt 0 ]; do
    case "$1" in
    --restart) restart=1; shift ;;
    --failed) failed=$2; shift 2 ;;
    *) shift ;;
    esac
done
# git's own variables would point it elsewhere (run from a hook); no prompt for a password or a host key
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR GIT_PREFIX
export GIT_TERMINAL_PROMPT=0
[ -n "$GIT_SSH_COMMAND" ] || export GIT_SSH_COMMAND="ssh -o BatchMode=yes"
g() { git -C "$dir" "$@"; }

fail() {
    msg=$(printf '%s' "$1" | grep -v '^\s*$' | tail -n 1)
    echo "failed ${msg:-git said nothing}"
    [ -n "$failed" ] && command -v notify-send >/dev/null &&
        notify-send -a ostrobar -i dialog-warning "$failed" "$msg"
    exit 0
}

[ "$(g rev-parse --is-inside-work-tree 2>/dev/null)" = true ] || { echo none; exit 0; }
up=$(g rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null) || { echo none; exit 0; }
remote=$(g config "branch.$(g symbolic-ref --short HEAD 2>/dev/null).remote")
[ -n "$remote" ] && [ "$remote" != . ] || { echo none; exit 0; }

out=$(timeout 60 git -C "$dir" fetch --quiet "$remote" 2>&1) || fail "$out"
n=$(g rev-list --count 'HEAD..@{u}')
own=$(g rev-list --count '@{u}..HEAD')
dirty=$(g status --porcelain --untracked-files=no)

case "$cmd" in
check)
    [ "$n" -gt 0 ] || { echo current; exit 0; }
    state=behind
    { [ "$own" -gt 0 ] || [ -n "$dirty" ]; } && state=changed
    echo "$state $n $(g rev-parse '@{u}')"
    news=$(python3 "$dir/elements/scripts/whatsnew.py" --dir "$dir" HEAD '@{u}' --headlines 2>/dev/null)
    if [ -n "$news" ]; then printf '%s\n' "$news"; else g log --format=%s -n 5 'HEAD..@{u}'; fi
    ;;
pull)
    [ "$n" -gt 0 ] || { echo ok; exit 0; }
    [ "$own" -eq 0 ] || fail "the folder has commits of its own: git pull by hand ($dir)"
    [ -z "$dirty" ] || fail "the folder has changes of its own: git pull by hand ($dir)"
    out=$(g merge --ff-only --quiet '@{u}' 2>&1) || fail "$out"
    echo ok
    # (at once, not --after: a restart the new files set off may hold that lock, and one that started
    # while the merge was still writing must be followed by one on the whole update)
    [ -n "$restart" ] && sh "$dir/elements/scripts/restart.sh" --reason "update ($up)" >/dev/null
    ;;
*)
    awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$0"; exit 2 ;;
esac
exit 0
