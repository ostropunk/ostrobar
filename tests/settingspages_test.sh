#!/usr/bin/env bash
# Every page of ⚙ All settings (a file each: pills/settings/*Page.qml) opens, has something for the
# keyboard to land on, and logs no error: a name a page can't see (it reaches the pill only through its
# `pill`) shows here. Where the bar runs (the VM), with ⚙ on the bar.
#     tests/settingspages_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
ipc bar pills 2>/dev/null | grep -q '"settings"' || { echo "FAIL no ⚙ on the bar (it couldn't be made, or config.json has none)"; exit 1; }
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }
put_back() { nav_off; ipc settings close >/dev/null; rest; }
trap put_back EXIT
bad=0; rest
pages=$(grep -oE '^ +\{ key: "[a-zA-Z]+"' "$SHELL_DIR/pills/settings/SettingsPill.qml" | cut -d'"' -f2)
[ "$(wc -w <<<"$pages")" -ge 13 ] || { echo "FAIL the pages' names not found in SettingsPill.qml: $pages"; exit 1; }
for s in $pages; do
    nav_off; l=$(log_lines)
    ipc settings section "$s" >/dev/null; sleep 1.5
    ipc bar nav >/dev/null; sleep 0.4
    list=$(navsays); first=$(navsays tab)
    w=$(warnings_since "$l" | grep -i "pills/settings\|TypeError\|ReferenceError" | head -3)
    if [ -n "$first" ] && [ "$first" != "$list" ] && [ -z "$w" ]; then echo "ok   $s: $first"
    else echo "FAIL $s: \"$first\" ${w}"; bad=1; fi
done
exit $bad
