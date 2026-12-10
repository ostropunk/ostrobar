#!/usr/bin/env bash
# The launcher's clipboard tab with nothing copied says one thing: "Nothing copied yet", not that and
# "Loading…" on top of each other (the list's "Loading…" waited for the emoji helper, which a bar
# just started hasn't asked yet). Read from what a screen reader gets (accessibility_tree.py: the
# empty list's text is said too), on a bar just started with an empty history. Where the bar runs
# with the launcher and cliphist (the VM): the history is moved aside and put back, the bar restarted.
#     tests/clipempty_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"launcher"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the launcher isn't on the bar"; exit 0; }
command -v cliphist >/dev/null || { echo "skip: no cliphist"; exit 0; }
db="$(sed -n 's/^db-path *= *//p' "${XDG_CONFIG_HOME:-$HOME/.config}/cliphist/config" 2>/dev/null)"
db="${db:-${XDG_CACHE_HOME:-$HOME/.cache}/cliphist/db}"; keep=$(mktemp -d)
[ -f "$db" ] && mv "$db" "$keep/db"
put_back() {
    rm -f "$db"; [ -f "$keep/db" ] && mv "$keep/db" "$db"; rm -rf "$keep"
    restart >/dev/null 2>&1
}
trap put_back EXIT
loading=$(ipc lang t launcher.loading); nothing=$(ipc lang t launcher.nothing_copied_yet)

restart QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 >/dev/null 2>&1
ipc launcher mode clipboard >/dev/null; sleep 2
tree=$(python3 "$TOOLS/accessibility_tree.py" quickshell 40 2>&1)
ipc launcher mode clipboard >/dev/null          # (closed again)
said() { grep -cF -- "$1" <<<"$tree"; }
bad=0
if [ "$(said "$nothing")" -ge 1 ]; then echo "ok   \"$nothing\" shown"; else echo "FAIL \"$nothing\" not shown"; bad=1; fi
if [ "$(said "$loading")" = 0 ]; then echo "ok   no \"$loading\""; else echo "FAIL \"$loading\" shown too ($(said "$loading")×)"; bad=1; fi
exit $bad
