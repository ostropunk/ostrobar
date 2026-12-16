#!/usr/bin/env bash
# Run the checks as one command, by where they can run.
#
#     tests/run.sh [quick]              the checks that need no running bar (~10 s): run before every commit
#                                       (the git pre-commit hook in devtools/git-hooks/ does)
#     tests/run.sh vm [--update DIR]    with the bar running, on a test machine (a VM): every pill reloads
#                                       (--update DIR: also an update from the older tree in DIR arriving),
#                                       changed files restart the bar, text sized right, nothing moves
#                                       while a card opens. Run it before every merge into a bar people use.
#     tests/run.sh all [--update DIR]   both
#
# Each check prints one line, ok or FAIL with its last output; the exit code is the number of failures.
# vm refuses to run outside a virtual machine (it restarts the bar and moves the pointer);
# OSTROBAR_TEST_HERE=1 runs it anyway.
cd "$(dirname "$(readlink -f "$0")")/.." || exit 1

fails=0
check() {
    local out rc t0=$SECONDS
    out=$("$@" 2>&1); rc=$?
    local took=$((SECONDS - t0)); [ $took -ge 5 ] && took="  (${took} s)" || took=""     # (where a round's minutes go)
    if [ $rc -eq 0 ]; then
        printf 'ok    %s%s\n' "$*" "$took"
    else
        printf 'FAIL  %s%s\n' "$*" "$took"
        # its FAIL lines first (a long test's may be further up than the tail), then its last lines
        printf '%s\n' "$out" | grep -E '^ *FAIL' | head -n 10 | sed 's/^/      /'
        printf '%s\n' "$out" | tail -n 15 | sed 's/^/      /'
        fails=$((fails + 1))
    fi
}

quick() {
    for t in structure links names layout rowarea compositor files secret_fields qmljs themeglyphs fstring privacy departures_when mapstyle dependencies; do
        [ -f "tests/$t.py" ] && check python3 "tests/$t.py" || check python3 "tests/${t}_test.py"
    done
    for t in configtext contrast imports install plural language languagekeys secretservice apply phonesend tidy themeapps themesave barupdate services calendarsync notifreply capturestate calendarzone fetch mailstatus keys; do
        check python3 "tests/${t}_test.py"
    done
    if command -v node >/dev/null; then
        for t in alarm ringer lockkeys calendarasks cardnav html clipsecret configtext rowboxes share sharewall shareids automations_conditions notifstreams notifmaps phonestatus atlasplugins brightness cardgrab clipthumbs settingslist mailcompose thememaker colournames cavaplayers datetime units; do check node "tests/${t}_test.js"; done
    else
        echo 'skip  node tests (node not installed)'
    fi
    if command -v qml6 >/dev/null || [ -x /usr/lib/qt6/bin/qml ]; then
        check sh tests/tabrow_test.sh
    else
        echo 'skip  tabrow_test.sh (qml6 not installed)'
    fi
    check python3 devtools/docs.py --check
    check python3 devtools/catalog.py --check
    check python3 devtools/language-check.py
}

vm() {
    if [ "${OSTROBAR_TEST_HERE:-}" != 1 ] && [ "$(systemd-detect-virt 2>/dev/null)" = none ]; then
        echo 'run.sh vm: this is not a virtual machine; these tests restart the bar and move the pointer.' >&2
        echo '           Run them in the test VM, or set OSTROBAR_TEST_HERE=1.' >&2
        exit 2
    fi
    # a password prompt holds the keyboard (the login keyring's, left locked by an autologin): every
    # test that uses the keyboard on the bar would fail, slowly, for that alone
    local prompt
    prompt=$(hyprctl clients -j 2>/dev/null | python3 -I -c 'import json,sys
print(" ".join(c["class"] for c in json.load(sys.stdin) if any(w in c["class"].lower() for w in ("prompter", "polkit", "pinentry"))))' 2>/dev/null)
    if [ -n "$prompt" ]; then
        echo "run.sh vm: a password prompt holds the keyboard ($prompt): answer it first (the keyring: unlock it)." >&2
        exit 2
    fi
    check bash tests/hotreload_test.sh
    [ -n "$update" ] && check bash tests/hotreload_test.sh --update "$update"
    check bash tests/autorestart_test.sh
    check bash tests/languagestart_test.sh
    check bash tests/glyphs.sh
    check bash tests/still_test.sh
    check bash tests/beside_test.sh
    check bash tests/sideglyph_test.sh
    check bash tests/sidefold_test.sh
    check bash tests/sidecard_test.sh
    check bash tests/cardgone_test.sh
    check bash tests/notifsopen_test.sh
    check bash tests/settingspages_test.sh
    check bash tests/pillsetting_test.sh
    check bash tests/statefile_test.sh
    check bash tests/traymenu_test.sh
    check bash tests/lastshot_test.sh
    check bash tests/sharewallpaper_test.sh
    check bash tests/cardscroll_test.sh
    check bash tests/thumbclose_test.sh
    check bash tests/pythonrows_test.sh
    check bash tests/imfocus_test.sh
    check bash tests/imtype_test.sh
    check bash tests/peektype_test.sh
    check bash tests/keyrebind_test.sh
    check bash tests/hyprbinds_test.sh
    check bash tests/settingskeys_test.sh
    check bash tests/weathermove_test.sh
    check bash tests/atlasname_test.sh
    check bash tests/depsearch_test.sh
    check bash tests/updatesfail_test.sh
    check bash tests/depfetch_test.sh
    check bash tests/depbell_test.sh
    check bash tests/themelook_test.sh
    check bash tests/themeeditor_test.sh
    check bash tests/cavaremote_test.sh
    check bash tests/sharequeue_test.sh
    check bash tests/mailretry_test.sh
    check bash tests/automationsnow_test.sh
    check bash tests/clipempty_test.sh
    check bash tests/dndipc_test.sh
    check bash tests/automationtab_test.sh
    check bash tests/settingsdropdown_test.sh
    check bash tests/streamready_test.sh
    check bash tests/locationrace_test.sh
    check bash tests/turnover_test.sh
}

tier=${1:-quick}; shift 2>/dev/null
update=
[ "${1:-}" = --update ] && update=${2:?--update needs a folder}

case "$tier" in
    quick) quick ;;
    vm)    vm ;;
    all)   quick; vm ;;
    *)     awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$0"; exit 2 ;;
esac
[ $fails -eq 0 ] && echo "all passed" || echo "$fails failed"
exit $fails
