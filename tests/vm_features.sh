#!/usr/bin/env bash
# The features of 2026-11-23/24 end to end, for a test machine (the VM): real packages installed and
# removed with pacman, the running bar asked over ipc. It changes the system (packages, Firefox's
# folder through sudo) and your config (put back at the end), so run it in the VM, not on your own
# machine:
#
#     tests/vm_features.sh            (the bar running; sudo asks for the password)
#
# What it checks (each a line ok / FAIL; exit 1 on a failure):
#   1. the unit tests: configtext, ConfigText.js (with node, if it's there), apply.py's browsers, the
#      install helper's watch, the Swedish strings
#   2. ipc theme apply: the bar writes the apps' files again
#   3. an app installed (qutebrowser): the bar sees it (ipc installs list), ./install.sh --apps
#      hooks it up, it's known then; its theme file is written
#   4. that app removed: out of themeApps in your config, on its own, within a minute
#   5. a pill's package removed (cava): the bar asks; --pills-keep; the package back: forgotten
#   6. Firefox: installed and started once, the bar puts the theme into its profile; the autoconfig
#      installed with sudo goes into /usr/lib/firefox
#   7. the setup scripts answer --status without asking anything
#   8. the look: the layout rules in the code (layout_test.py), text sized by what it draws
#      (glyphs.sh: icons, fallback fonts, scripts, emoji), each pill's room even on both sides
#      (padding.py on a shot of the bar)
#   9. hot reload: every pill on the bar reloads in place (hotreload_test.sh); with OLD=<dir> (an
#      older version of the bar's folder, git archive) also an update from it arriving in the running bar
# What it can't see (colours, the notifications, clicks): tests/README.md, "By hand".
set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="$HOME/.config/quickshell/ostrobar"
CONF="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/ostrobar"
pass=0 fail=0
ok() { if eval "$2"; then echo "ok   $1"; pass=$((pass + 1)); else echo "FAIL $1"; fail=$((fail + 1)); fi; }
ipc() { qs -p "$TARGET" ipc call "$@"; }
# until a condition holds, at most $1 seconds
until_ok() { local t=$1; shift; for _ in $(seq 1 "$t"); do eval "$*" && return 0; sleep 1; done; return 1; }
keeps_pill() { python3 -c "import json; exit(0 if json.load(open('$STATE/apps.json')).get('keepPills', {}).get('$1') else 1)" 2>/dev/null; }
themeapps_has() { python3 -c "import sys; sys.path.insert(0, '$HERE/elements/scripts'); import configtext as c; sys.exit(0 if '$1' in c.loads(c.read()).get('themeApps', {}) else 1)"; }

qs list --all 2>/dev/null | grep -q "$TARGET/shell.qml" || { echo "the bar isn't running (qs -p $TARGET)"; exit 2; }
[ -f "$CONF" ] && cp "$CONF" /tmp/vm_features.config.json
sudo -v || exit 2

echo "── 1. unit tests"
ok "configtext: one entry at a time" "python3 '$HERE/tests/configtext_test.py' >/dev/null"
if command -v node >/dev/null; then ok "ConfigText.js: one entry at a time" "node '$HERE/tests/configtext_test.js' >/dev/null"
else echo "skip ConfigText.js (no node)"; fi
ok "apply.py: browsers and qutebrowser" "python3 '$HERE/tests/apply_test.py' >/dev/null"
ok "install.py: following what's installed" "python3 '$HERE/tests/install_test.py' >/dev/null"
ok "Swedish: nothing missing" "python3 '$HERE/devtools/language-check.py' sv >/dev/null"
ok "card navigation" "node '$HERE/tests/cardnav_test.js' >/dev/null"

echo "── 2. ipc theme apply"
n=$(qs log -p "$TARGET" 2>/dev/null | grep -c "theme →")
ipc theme apply
ok "the bar wrote the apps' files again" "until_ok 15 '[ \$(qs log -p \"$TARGET\" 2>/dev/null | grep -c \"theme →\") -gt $n ]'"

echo "── 3. an app installed: qutebrowser"
sudo pacman -S --noconfirm --needed qutebrowser >/dev/null
ok "the bar sees it (within 40 s of pacman)" "until_ok 40 'ipc installs list | grep -q qutebrowser'"
"$HERE/install.sh" --apps qutebrowser </dev/null >/tmp/vm_features.apps.log 2>&1   # every question: its default
ok "--apps hooked it up (config.py sources the theme)" "grep -q ostrobar/theme/qutebrowser.py ~/.config/qutebrowser/config.py"
ipc installs check
ok "known now: not asked any more" "until_ok 10 '! ipc installs list | grep -q qutebrowser'"
ok "its theme file is written" "until_ok 15 '[ -f \"$STATE/theme/qutebrowser.py\" ]'"
ok "the file says the theme's scheme" "grep -q preferred_color_scheme '$STATE/theme/qutebrowser.py'"

echo "── 4. that app removed"
ok "in themeApps before" "themeapps_has qutebrowser"
sudo pacman -Rns --noconfirm qutebrowser >/dev/null
ok "out of themeApps in your config (within 60 s)" "until_ok 60 '! themeapps_has qutebrowser'"
ok "a copy of the config from before" "ls '$STATE'/config-*.json >/dev/null 2>&1"

echo "── 5. a pill's package removed: cava"
if python3 -c "import sys; sys.path.insert(0, '$HERE/elements/scripts'); import needs, configtext as c; sys.exit(0 if 'cava' in needs.used_pills(c.merged(c.read())) else 1)"; then
    sudo pacman -Rdd --noconfirm cava >/dev/null
    ok "the bar asks about the cava pill" "until_ok 40 'ipc installs list | grep -q \"\\\"pill\\\":\\\"cava\\\"\"'"
    python3 "$HERE/commands/install.py" --pills-keep cava
    ipc installs check
    ok "--pills-keep: asked no more" "until_ok 10 '! ipc installs list | grep -q cava'"
    ok "kept" "keeps_pill cava"
    sudo pacman -S --noconfirm cava >/dev/null
    ok "the package back: forgotten" "until_ok 40 '! keeps_pill cava'"
else
    echo "skip (no cava pill on the bar)"
fi

echo "── 6. Firefox"
sudo pacman -S --noconfirm --needed firefox >/dev/null
timeout 20 firefox --headless --no-remote about:blank >/dev/null 2>&1   # its first start makes the profile
ipc theme apply
prof=$(python3 -c "import sys; sys.path.insert(0, '$HERE/theming'); import apply; p = apply.mozilla_profile(apply.profiles_in(apply.CONFIG / 'mozilla/firefox', apply.HOME / '.mozilla/firefox')); print(p or '')")
ok "a profile" "[ -n '$prof' ]"
ok "the theme linked into it" "until_ok 20 '[ -L \"$prof/chrome/ostrobar.css\" ] && [ -L \"$prof/chrome/userChrome.css\" ] && [ -L \"$prof/user.js\" ]'"
ok "firefox.css has the colours" "grep -q -- '--ob-bg:' '$STATE/theme/firefox.css'"
sudo "$HERE/theming/apps/autoconfig/install.sh" >/dev/null
ok "the autoconfig in Firefox's folder" "[ -f /usr/lib/firefox/ostrobar.cfg ] && [ -f /usr/lib/firefox/defaults/pref/ostrobar-autoconfig.js ]"
ok "the pacman hook" "[ -f /etc/pacman.d/hooks/ostrobar-autoconfig.hook ]"

echo "── 7. the setup scripts' --status"
for p in calendar weather departures phone mail; do
    s="$HERE/pills/$p/scripts/setup.py"
    [ -f "$s" ] || continue
    ok "$p: answers without asking" "timeout 20 python3 -I '$s' --status </dev/null >/dev/null 2>&1; [ \$? -le 1 ]"
done

echo "── 8. the look"
ok "layout rules: Glyph in the tabs, nothing beside the tabs by hand" "python3 '$HERE/tests/layout_test.py' >/dev/null"
ok "TabRow: every part centred across the row" "'$HERE/tests/tabrow_test.sh' >/dev/null"
ok "text sized by what it draws (icons, fallback fonts, scripts, emoji)" "'$HERE/tests/glyphs.sh' >/dev/null"
. "$HERE/tests/lib.sh"; rest; sleep 1
read -r SX SY SW SH < <(screen_geom "$(main_screen)")
grim -g "$SX,$SY ${SW}x40" /tmp/vm_features.bar.png
ipc bar pills > /tmp/vm_features.pills.json
ok "every pill as much room left as right (padding.py)" "python3 '$HERE/tests/padding.py' /tmp/vm_features.bar.png /tmp/vm_features.pills.json >/dev/null"

echo "── 9. hot reload"
ok "every pill reloads in place" "'$HERE/tests/hotreload_test.sh' >/tmp/vm_features.hotreload.log 2>&1"
[ -n "${OLD:-}" ] && ok "an update from $OLD reloads cleanly" "'$HERE/tests/hotreload_test.sh' --update '$OLD' >>/tmp/vm_features.hotreload.log 2>&1"

# your config as it was
[ -f /tmp/vm_features.config.json ] && cp /tmp/vm_features.config.json "$CONF"
echo
echo "$pass passed, $fail failed  (the install helper's run: /tmp/vm_features.apps.log)"
[ "$fail" -eq 0 ]
