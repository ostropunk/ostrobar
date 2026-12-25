# bash tests/vm/updates.sh: package updates, with stand-ins for what checks, installs and tells of them, and a real terminal.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; pkill -f "class ostrobar-[u]pdates"; rm -rf "${TEST_DIR:?}"' EXIT
is_shown() { tab_value updates 'tab is not None and tab["width"] > 0'; }
request_count() { grep -c "$1" "$TEST_DIR/requests"; }
update_window_titles() { timeout 5 hyprctl clients -j | python3 -c 'import json, sys; print(*[window["title"] for window in json.load(sys.stdin) if window["class"] == "ostrobar-updates"])'; }
mkdir "$TEST_DIR/bin"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/check-error"
cat >"$TEST_DIR/bin/checkupdates" <<S
#!/bin/sh
echo "checkupdates \$*" >>"$TEST_DIR/requests"; sleep 0.7
[ -e "$TEST_DIR/fail-once" ] && { rm "$TEST_DIR/fail-once"; echo 'error: locked' >&2; exit 1; }
[ -s "$TEST_DIR/check-error" ] && { cat "$TEST_DIR/check-error" >&2; exit 1; }
[ -s "$TEST_DIR/repositories" ] || exit 2
cat "$TEST_DIR/repositories"
S
cat >"$TEST_DIR/bin/yay" <<S
#!/bin/sh
echo "yay \$*" >>"$TEST_DIR/requests"
case \$1 in -Syu) echo "installing"; : >"$TEST_DIR/repositories"; : >"$TEST_DIR/aur" ;; *) [ -s "$TEST_DIR/aur" ] || exit 1; cat "$TEST_DIR/aur" ;; esac
S
printf '#!/bin/sh\necho "sudo $*" >>"%s/requests"\n' "$TEST_DIR" >"$TEST_DIR/bin/sudo"
printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH TERMINAL=
printf 'firefox 133.0-1 -> 134.0-1\nlibreoffice-fresh-a-long-name-of-a-package 24.8.3.2-1 -> 24.8.4.2.r1207.g5a42dd56-1\n' >"$TEST_DIR/repositories"; echo 'ostro-git r12.abc -> r14.def' >"$TEST_DIR/aur"
UPDATES_STATE_DIR=$TEST_DIR/state/ostrobar/pills/updates; mkdir -p "$UPDATES_STATE_DIR"; python3 - "$UPDATES_STATE_DIR/updates.json" <<'P'
import json, sys, time
package = lambda name, old, new: {"name": name, "from": old, "to": new}
json.dump({"checked": int(time.time() - 60) * 1000, "repositories": [package("firefox", "133.0-1", "134.0-1"), package("libreoffice-fresh-a-long-name-of-a-package", "24.8.3.2-1", "24.8.4.2.r1207.g5a42dd56-1")],
    "aur": [package("ostro-git", "r12.abc", "r14.def")], "helper": "yay", "errors": [], "names": ["firefox", "libreoffice-fresh-a-long-name-of-a-package", "ostro-git"]}, open(sys.argv[1], "w"))
P
write_config <<<'{ "bar": { "left": ["clock", "updates"] }, "hoverPeek": true }'
start_bar

echo "== what was found before it started"
expect "isn't shown: it may be updated by now" "$(ostrobar updates count) $(is_shown)" "0 False"

echo "== by itself, a minute after it started"
expect "not at once" "$(request_count .)" 0
expect "the first check is made a minute after the start" "$(wait_until 'request_count checkupdates' 1 650)" 1; expect "the AUR too" "$(wait_until 'request_count "yay -Qua"' 1)" 1; sleep 1; expect "nothing's new: nothing's said" "$(cat "$TEST_DIR/notifications")" ""
expect "'updates count' prints 3" "$(ostrobar updates count)" 3; expect "it's on the bar" "$(is_shown)" True; screenshot Virtual-1 updates-tab
UPDATES_POINT="$(tab_center updates)"; record_focus; click $UPDATES_POINT; sleep 0.6; screenshot Virtual-1 updates-card
expect "when, and by what" "$(move_focus_to 'checked' $LEFT | sed 's/[0-9][0-9]*:[0-9][0-9]/TIME/')" "label: 3 updates, checked TIME, yay"
expect "the card counts the updates from the repositories" "$(move_focus_to Repositories)" "label: Repositories, 2"; expect "one of them" "$(move_focus_to firefox)" "label: firefox, from 133.0-1 to 134.0-1"
expect "the card counts the updates from the AUR" "$(move_focus_to AUR)" "label: AUR, 1"; expect "and its one" "$(move_focus_to ostro)" "label: ostro-git, from r12.abc to r14.def"; press_key $ESC; move_cursor 900 600

echo "== ↻"
echo 'vim 9.1-1 -> 9.2-1' >>"$TEST_DIR/repositories"; record_focus; click $UPDATES_POINT; move_focus_to "Check for updates" $TAB >/dev/null; take_announcements >/dev/null; press_key $SPACE; screenshot Virtual-1 updates-checking
expect "a new one is found" "$(wait_until 'ostrobar updates count' 4)" 4; sleep 0.3; expect "and it's said" "$(take_announcements | sed 's/[0-9][0-9]*:[0-9][0-9]/TIME/')" "checking…;4 updates, checked TIME, yay"; expect "a notification says that there's a new update" "$(wait_until 'cat "$TEST_DIR/notifications"' '-a ostrobar -i system-software-update -- 4 updates vim')" "-a ostrobar -i system-software-update -- 4 updates vim"; press_key $ESC; move_cursor 900 600

echo "== a check that fails"
CHECKS_BEFORE=$(request_count checkupdates); touch "$TEST_DIR/fail-once"; ostrobar updates check >/dev/null
expect "once: it's tried again" "$(wait_until 'request_count checkupdates' $((CHECKS_BEFORE + 2)))" $((CHECKS_BEFORE + 2)); sleep 1.5; expect "and nothing is said of it" "$(ostrobar updates count) $(record_focus; ostrobar bar focusPill updates >/dev/null; sleep 0.6; focused)" "4 button: Updates, 4"; press_key $ESC
echo 'error: no network' >"$TEST_DIR/check-error"; ostrobar updates check >/dev/null; expect "only the AUR's are known" "$(wait_until 'ostrobar updates count' 1)" 1
: >"$TEST_DIR/aur"; ostrobar updates check >/dev/null; expect "none, and it's on the bar all the same" "$(wait_until 'ostrobar updates count' 0) $(is_shown)" "0 True"
ostrobar bar focusPill updates >/dev/null; sleep 0.6; expect "it says why" "$(focused)" "button: Updates, checkupdates: error: no network"; press_key $ESC; click $UPDATES_POINT; sleep 0.6; screenshot Virtual-1 updates-failed; move_cursor 900 600; press_key $ESC
: >"$TEST_DIR/check-error"; echo 'ostro-git r12.abc -> r14.def' >"$TEST_DIR/aur"; ostrobar updates check >/dev/null; expect "it works again" "$(wait_until 'ostrobar updates count' 4)" 4; sleep 0.5; expect "and those aren't told again" "$(wc -l <"$TEST_DIR/notifications")" 1

echo "== the update"
CHECKS_BEFORE=$(request_count checkupdates); move_cursor 900 600; record_focus; click $UPDATES_POINT; move_focus_to "Update\$" $TAB >/dev/null; press_key $SPACE
expect "Update opens a terminal" "$(wait_until update_window_titles Updates)" Updates; expect "the card is closed" "$(wait_until 'tab_value updates "tab and tab[\"open\"]"' None)" None; expect "the terminal runs yay -Syu" "$(wait_until 'request_count "yay -Syu"' 1)" 1
expect "it's checked again" "$(wait_until 'request_count checkupdates' $((CHECKS_BEFORE + 1)))" $((CHECKS_BEFORE + 1)); expect "nothing waits: it's gone from the bar" "$(wait_until is_shown False)" False; screenshot Virtual-1 updates-terminal
expect "the terminal waits" "$(update_window_titles)" Updates; move_cursor 900 600; press_key $ENTER; expect "Enter closes the terminal when the update is done" "$(wait_until update_window_titles "")" ""

echo "== without a helper, and very many"
for number in $(seq 700); do echo "package-$number 1.$number-1 -> 2.$number-1"; done >"$TEST_DIR/repositories"; echo 'ostro-git r12.abc -> r14.def' >"$TEST_DIR/aur"
write_config <<<'{ "bar": { "left": ["clock", { "updates": { "helper": "none" } }] }, "language": "sv" }'
sleep 1.5; ostrobar updates check >/dev/null; expect "the AUR isn't asked" "$(wait_until 'ostrobar updates count' 700)" 700
click $UPDATES_POINT; sleep 1; screenshot Virtual-1 updates-many; expect "a card all the same" "$(tab_value updates 'tab["open"]')" full
press_key $ESC; ostrobar updates update >/dev/null; expect "without a helper, the update is made with pacman" "$(wait_until 'request_count "sudo pacman -Syu"' 1)" 1; wait_until update_window_titles Uppdateringar >/dev/null; press_key $ENTER
finish 'updates: .*glfw error'
