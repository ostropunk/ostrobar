#!/usr/bin/env bash
# ⚙ → Keyboard shortcuts (pills/settings/SettingsPill.qml keysPage, KeyMap.listen): every part of keys.json
# with its actions in words; the bar's own Hyprland binds shown there, not again under Hyprland's other
# keys. By the keyboard: + on "Right" (bar.right), then a real n (ydotool): added in keys.json, the
# bar's → now moves on n too; Enter on its "n" chip takes it off again. + then Esc: nothing changes.
# The only key of one of the bar's own actions stays (else the bar can't be driven): its chip says so.
# keys.json put back. Where the bar runs with ydotoold (else: skipped).
#     tests/settingskeys_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export YDOTOOL_SOCKET=${YDOTOOL_SOCKET:-/tmp/ydotool.sock}
command -v ydotool >/dev/null && [ -S "$YDOTOOL_SOCKET" ] || { echo "skip: no ydotoold"; exit 0; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$@"; }
K="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/keys.json"
keep=$(mktemp); cp "$K" "$keep"
put_back() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings close >/dev/null; cat "$keep" > "$K"; rm -f "$keep"; sleep 1; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
right=$(say bar.key_right); nav=$(say bar.key_nav); back=$(say bar.key_back)
add_right=$(say settings.add_a_key_to "action=$right")
open_sec() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; ipc settings section keys >/dev/null; sleep 1.5; ipc bar nav >/dev/null; sleep 0.4; }
# Tab until the stop says TEXT (exactly); 1 if it never does
to() { for _ in $(seq 1 120); do [ "$(navsays tab)" = "$1" ] && return 0; done; echo "  never reached: $1"; return 1; }
stops() { for _ in $(seq 1 140); do navsays tab; done | awk '!seen[$0]++'; }
bar_right() { python3 -I -c 'import json, sys; sys.path.insert(0, sys.argv[1]); import needs
print(json.dumps(needs.loads(open(sys.argv[2]).read())["bar"]["bar.right"]))' "$SHELL_DIR/elements/scripts" "$K"; }

open_sec
all=$(stops)
grep -qx "$(say settings.remove_the_key "key=Super+b" "action=$nav")" <<<"$all"
check "the bar's Hyprland binds listed (Super+b: $nav)" $?
grep -qx "$add_right" <<<"$all"; check "the bar's navigation listed ($right)" $?
! grep -q "exec_cmd" <<<"$all"; check "…and not again as a bare exec_cmd under Hyprland's other keys" $?
before=$(bar_right)

open_sec; to "$add_right" || exit 1
navsays enter >/dev/null; sleep 0.4
ydotool key 49:1 49:0 >/dev/null; sleep 2.5          # (n)
[ "$(bar_right)" = '["Right", "n"]' ]; check "+ on $right, then a real n: keys.json has it ($(bar_right))" $?
ipc bar nav >/dev/null; sleep 0.3; ipc settings close >/dev/null; sleep 0.5
rest; ipc bar nav >/dev/null; sleep 0.5; for _ in $(seq 1 30); do ipc bar navKey left >/dev/null; done
a=$(navsays); ydotool key 49:1 49:0 >/dev/null; sleep 0.6; b=$(navsays)
[ "${a%% *}" != "${b%% *}" ]; check "…n moves along the bar now ($a → $b)" $?

open_sec; to "$(say settings.remove_the_key "key=n" "action=$right")" || exit 1
navsays enter >/dev/null; sleep 2
[ "$(bar_right)" = "$before" ]; check "Enter on its n chip: taken off again ($(bar_right))" $?

open_sec; to "$add_right" || exit 1
navsays enter >/dev/null; sleep 0.4
ydotool key 1:1 1:0 >/dev/null; sleep 1.5            # (Esc)
[ "$(bar_right)" = "$before" ]; check "+ then Esc: nothing changes" $?
[ "$(navsays)" != off ]; check "…the keyboard still in ⚙ (Esc went to the listening, not the bar)" $?

if [ "$(python3 -I -c 'import json, sys; sys.path.insert(0, sys.argv[1]); import needs
print(len(needs.loads(open(sys.argv[2]).read())["bar"]["bar.back"]))' "$SHELL_DIR/elements/scripts" "$K")" = 1 ]; then
    open_sec; to "$(say settings.the_only_key "key=Escape" "action=$back")"
    check "the only key of $back: its chip says it stays" $?
    k=$(cat "$K"); navsays enter >/dev/null; sleep 1.5
    [ "$(cat "$K")" = "$k" ]; check "…and Enter on it leaves keys.json as it was" $?
fi
exit $bad
