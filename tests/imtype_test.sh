#!/usr/bin/env bash
# Japanese and Chinese typed through the input method into a bar text field (the launcher's search):
# fcitx5 with mozc ("nihon" → 日本) and pinyin ("zhongwen" → 中文). The keys come from ydotool, a
# keyboard to Hyprland, so they reach fcitx5 as typed ones would (wtype's don't); the field's text is
# read back by selecting and copying it. Where the bar runs with QT_IM_MODULE(S) set, fcitx5-remote and
# a running ydotoold (YDOTOOL_SOCKET, default /tmp/ydotool.sock); an engine not in fcitx5's profile is
# skipped. Each with the pointer on the card and away from it. Puts back the input method, the clipboard and the launcher.
#     tests/imtype_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
pid=$(pgrep -f "^qs -p" | head -1)
tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | grep -q '^QT_IM_MODULES\?=.' || { echo "skip: the bar runs without an input method"; exit 0; }
command -v fcitx5-remote >/dev/null && pgrep -x fcitx5 >/dev/null || { echo "skip: no fcitx5 running"; exit 0; }
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold (sudo ydotoold --socket-path=$YDOTOOL_SOCKET --socket-perm=0666)"; exit 0; }
grep -q '"launcher"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the launcher isn't on the bar"; exit 0; }
is_open() { ipc bar pills | python3 -I -c "import json,sys; sys.exit(0 if any(p['type']=='launcher' and p.get('pinned') for p in json.load(sys.stdin)) else 1)"; }
key() { ydotool key "$@" >/dev/null; sleep 0.3; }
SPACE="57:1 57:0"; RETURN="28:1 28:0"; SELECT_ALL="29:1 30:1 30:0 29:0"; COPY="29:1 46:1 46:0 29:0"
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
clip=$(mktemp); wl-paste -n > "$clip" 2>/dev/null; im=""
put_back() { [ -n "$im" ] && fcitx5-remote -s "$im"; is_open && ipc launcher toggle >/dev/null
             wl-copy < "$clip" >/dev/null 2>&1; rm -f "$clip"; }
trap put_back EXIT

# type ENGINE KEYS ENDKEYS…: opens the launcher, types KEYS with ENGINE on, then ENDKEYS (commit);
# prints the search field's text; $where: card or desktop
typed() {
    local engine=$1 keys=$2; shift 2
    rest; wl-copy "-" >/dev/null 2>&1; ipc launcher toggle >/dev/null
    for _ in $(seq 1 10); do is_open && break; sleep 0.3; done; sleep 0.5
    # the pointer on the card (the bar's own keyboard, the usual case) or over the desktop (a keybind)
    if [ "$where" = card ]; then read -r x y < <(pill launcher); warp "$x" $(( y + 60 )); sleep 0.5; fi
    [ -z "$im" ] && im=$(fcitx5-remote -n)
    fcitx5-remote -s "$engine"; sleep 0.3
    [ "$(fcitx5-remote -n)" = "$engine" ] || { ipc launcher toggle >/dev/null; echo "no-engine"; return; }
    ydotool type -d 40 "$keys" >/dev/null; sleep 0.8
    for k in "$@"; do key $k; done
    key $SELECT_ALL; key $COPY
    wl-paste -n; fcitx5-remote -s "$im"; ipc launcher toggle >/dev/null; sleep 0.5
}
for where in card desktop; do
    for t in "mozc nihon 日本 SPACE RETURN" "pinyin zhongwen 中文 SPACE"; do
        read -r engine keys want ends <<<"$t"
        endkeys=(); for e in $ends; do endkeys+=("${!e}"); done
        got=$(typed "$engine" "$keys" "${endkeys[@]}")
        if [ "$got" = "no-engine" ]; then echo "skip $engine: not in fcitx5's profile"; continue; fi
        check "$engine, pointer on the $where: \"$keys\" → $want (got \"$got\")" '[ "$got" = "$want" ]'
    done
done
rest
exit $bad
