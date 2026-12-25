# bash tests/vm/packages.sh: the packages built as they will be, a few of them installed, the bar run from /usr, and set up by `ostrobar setup`. They're removed afterwards.
BIN=/usr/bin/ostrobar
. "$(dirname "$0")/probe.sh"
PACMAN="sudo pacman --config $TEST_DIR/pacman.conf --noconfirm"
# The set-up starts the bar, the wallpaper and the clipboard history. Stop them, or they would still run in the next test.
trap 'stop_bar 2>/dev/null; pkill -x ostrobar; pkill -x hyprpaper; pkill -f "^wl-paste .*cliphist store"; [ ! -f "$TEST_DIR/pacman.before" ] || sudo cp "$TEST_DIR/pacman.before" /etc/pacman.conf; sudo pacman --noconfirm -Rn $(pacman -Qq | grep "^ostrobar") >/dev/null 2>&1; rm -rf "${TEST_DIR:?}"; sudo rm -rf "${PACKAGE_REPO:?}"' EXIT
# pacman reads the repository as a user of its own.
PACKAGE_REPO=$(sudo mktemp -d /srv/ostrobar-test.XXXX); sudo chown "$USER" "$PACKAGE_REPO"; chmod 755 "$PACKAGE_REPO"

echo "== built"
mkdir "$TEST_DIR/src"; (cd "$REPO" && tar --exclude=./target --exclude=./theming/cursor --exclude=./.git -cf - .) | tar -xf - -C "$TEST_DIR/src"
(cd "$TEST_DIR/src" && git init -q -b main && git add -A && git -c user.name=test -c user.email=test@localhost commit -qm test)
OSTROBAR_REPO=$TEST_DIR/src OSTROBAR_PACMAN_REPO=$PACKAGE_REPO timeout 1500 bash "$TEST_DIR/src/packaging/arch/local-repo.sh" --nocheck >"$TEST_DIR/build" 2>&1 || { grep -E "^error|ERROR" -A8 "$TEST_DIR/build" | head -40; tail -5 "$TEST_DIR/build"; echo "1 failed"; exit 1; }
grep -E "WARNING" "$TEST_DIR/build" | sort | uniq -c | head -5; du -sh "$PACKAGE_REPO" | cut -f1
expect "one for each pill, and the bar's" "$(ls "$PACKAGE_REPO"/*.pkg.tar.zst | wc -l)" "$(($(ls -d "$REPO"/pills/*/Cargo.toml | wc -l) - 1))"

echo "== installed"
{ cat /etc/pacman.conf; printf '\n[ostrobar]\nSigLevel = Optional TrustAll\nServer = file://%s\n' "$PACKAGE_REPO"; } >"$TEST_DIR/pacman.conf"
timeout 600 $PACMAN -Sy --needed ostrobar ostrobar-clock ostrobar-lockkey >"$TEST_DIR/install" 2>&1 || { tail -15 "$TEST_DIR/install"; fail "pacman installs the packages"; }
expect "three of them" "$(pacman -Qq | grep '^ostrobar' | paste -sd' ')" "ostrobar ostrobar-clock ostrobar-lockkey"
expect "what a pill needs came along" "$(pacman -Qq pipewire sound-theme-freedesktop 2>/dev/null | paste -sd' ')" "pipewire sound-theme-freedesktop"
expect_none "nothing in it names where it was built" "$TEST_DIR" <(echo "$TEST_DIR") /usr/share/ostrobar
expect "the list of all pills" "$(python3 -c 'import json; pills = json.load(open("/usr/share/ostrobar/pills.json")); print(pills["mail"]["package"], pills["clock"]["title"]["sv"])')" "ostrobar-mail Klocka"
expect "the crates' licences" "$(grep -c 'tiny-skia' /usr/share/licenses/ostrobar/crates.txt | sed 's/[1-9][0-9]*/yes/')" yes
expect "every file's everybody's to read" "$(find /usr/share/ostrobar /usr/lib/ostrobar -perm -o=r | wc -l | sed 's/^[1-9].*/all/') $(find /usr/share/ostrobar /usr/lib/ostrobar ! -perm -o=r | wc -l)" "all 0"

echo "== run"
write_config <<<'{ "theme": "nord/dark", "bar": { "left": ["clock", "lockKey"], "right": ["battery", "settings"] } }'
cd /; start_bar; screenshot Virtual-1 installed
expect "the pills are those in /usr" "$(for pid in $(pgrep -P $BAR_PID -f ostrobar-; pgrep -f '^/usr/lib/ostrobar/ostrobar-'); do readlink /proc/$pid/exe; done | sort -u | grep -c '^/usr/lib/ostrobar/ostrobar-')" 3
expect "one that isn't installed is said, with its package" "$(ostrobar config problems | grep -c ostrobar-battery)" 1
timeout 300 $PACMAN -S ostrobar-battery >>"$TEST_DIR/install" 2>&1; sleep 4
expect "installed meanwhile, it comes" "$(pgrep -f '^/usr/lib/ostrobar/ostrobar-battery' | wc -l), $(ostrobar config problems | grep -c battery)" "1, 0"
ostrobar settings section theme; sleep 1; expect "the settings open in the installed bar" "$(card_state | grep -c full)" 1; screenshot Virtual-1 settings; ostrobar settings close
ostrobar theme set gruvbox/light >/dev/null; sleep 1; expect "the installed bar can change to another theme" "$(ostrobar theme get)" gruvbox/light

echo "== set up"
stop_bar; sudo pacman --noconfirm -Rn ostrobar-clock ostrobar-lockkey ostrobar-battery >/dev/null 2>&1; rm -f "$CONFIG" "$TEST_DIR/state/ostrobar/temporary-choices.json"
# The set-up asks the system's own pacman.
sudo cp /etc/pacman.conf "$TEST_DIR/pacman.before"; sudo cp "$TEST_DIR/pacman.conf" /etc/pacman.conf
mkdir -p "$TEST_DIR/config/hypr"; HYPRLAND_CONFIG=$TEST_DIR/config/hypr/hyprland.lua
printf 'hl.on("hyprland.start", function ()\n    hl.exec_cmd("waybar")\nend)' >"$HYPRLAND_CONFIG"; cp "$HYPRLAND_CONFIG" "$TEST_DIR/lua.before"
run_setup() { LANG=C.UTF-8 timeout 900 python3 "$REPO/tests/vm/answer_questions.py" "$TEST_DIR/answers" ostrobar setup "$@" >"$TEST_DIR/setup-output" 2>&1 || { tail -5 "$TEST_DIR/setup-output"; fail "the set-up ends without an error"; }; }
item_number() { tr -d '\r' <"$TEST_DIR/setup-output" | sed -n "/$1/,\$p" | grep -m1 " $2" | awk '{print $1}'; }
: >"$TEST_DIR/answers"; run_setup --dry-run
expect "tried: nothing's changed" "$([ -e "$CONFIG" ] && echo a config) $(cmp "$HYPRLAND_CONFIG" "$TEST_DIR/lua.before" && echo same) $(pacman -Qq | grep -c '^ostrobar')" " same 1"
{ printf 'pills on the bar.*Write numbers\tn\npills on the bar.*None are chosen\t%s\n' "$(item_number '1. The pills' Clock) $(item_number '1. The pills' 'Lock key') $(item_number '1. The pills' Settings)"
  printf 'theme:.*number\t%s\n' "$(item_number '2. The apps' nord/dark)"; printf 'arrows too\ty\nStop it from starting\ty\nStart the bar\tn\nUse it\tn\n'; } >"$TEST_DIR/answers"
run_setup; grep -a "never asked" "$TEST_DIR/setup-output"
expect "the packages came" "$(pacman -Qq | grep '^ostrobar' | paste -sd' ')" "ostrobar ostrobar-clock ostrobar-lockkey"
expect "the set-up writes the chosen theme, keys and pills in the config" "$(python3 -c 'import json, re, sys; config = json.loads(re.sub(r"^\s*//.*", "", open(sys.argv[1]).read(), flags=re.M)); print(config["theme"], config["keyboardVim"], config["bar"]["right"])' "$CONFIG")" "nord/dark True [{'session': [{'lockKey': {'key': 'num'}}, {'lockKey': {'key': 'caps'}}, 'settings']}]"
expect "Hyprland's: no waybar, and the bar" "$(grep -c '^    -- hl.exec_cmd("waybar")' "$HYPRLAND_CONFIG"), $(grep -c '^    hl.exec_cmd("ostrobar")' "$HYPRLAND_CONFIG")" "1, 1"
Hyprland --verify-config -c "$HYPRLAND_CONFIG" >"$TEST_DIR/verified" 2>&1; expect "Hyprland can read it" "$?" 0; grep -iE "error" "$TEST_DIR/verified" | head -3
expect "Hyprland and the terminal read the theme" "$(grep -c '/theme/hyprland.lua\|"ostrobar-cursor"' "$HYPRLAND_CONFIG"), $(grep -c '/theme/kitty.conf' "$TEST_DIR/config/kitty/kitty.conf")" "3, 1"
start_bar; screenshot Virtual-1 set-up
expect "those files are there" "$(sed -n 's/^include //p' "$TEST_DIR/config/kitty/kitty.conf" | xargs ls | wc -l), $(ls "$TEST_DIR/state/ostrobar/theme/hyprland.lua" | wc -l)" "1, 1"
# Hyprland in the VM already uses Super+B, and the bar should say so.
expect "the bar runs as it was set up" "$(ostrobar theme get) $(pgrep -f '^/usr/lib/ostrobar/ostrobar-' | wc -l) $(ostrobar config problems | grep -vc '^keys.json\|^none$')" "nord/dark 3 0"
expect "its keys are where the line says" "$([ -s "$TEST_DIR/state/ostrobar/keys/hyprland.lua" ] && grep -c "keys/hyprland.lua" "$HYPRLAND_CONFIG")" 1
printf 'Use it\tn\n' >"$TEST_DIR/answers"; run_setup
expect "once more: nothing to do" "$(grep -ac 'don.t need to change\|packages are installed\|already starts when you log in\|shortcuts are already in\|bar is running' "$TEST_DIR/setup-output")" 5
set_up_file_count() { ls "$CONFIG" "$TEST_DIR/config/kitty/kitty.conf" 2>/dev/null | wc -l; }; expect "the config and the terminal's are there before 'setup --undo'" "$(set_up_file_count)" 2
stop_bar; run_setup --undo
expect "'setup --undo' puts Hyprland's config back and removes the files" "$(cmp "$HYPRLAND_CONFIG" "$TEST_DIR/lua.before" && echo same) $(set_up_file_count)" "same 0"

echo "== a system where Hyprland was never started"
rm -f "$HYPRLAND_CONFIG"
: >"$TEST_DIR/answers"; run_setup --dry-run
expect "tried: it isn't made" "$([ -e "$HYPRLAND_CONFIG" ] && echo made)" ""
{ printf 'pills on the bar.*Write numbers\tn\npills on the bar.*None are chosen\t%s\n' "$(item_number '1. The pills' Clock) $(item_number '1. The pills' Launcher)"; printf 'Make it\ty\nUse it\ty\nWhich one do you want to install\t3\n'; } >"$TEST_DIR/answers"
run_setup; grep -a "never asked" "$TEST_DIR/setup-output"
Hyprland --verify-config -c "$HYPRLAND_CONFIG" >"$TEST_DIR/verified" 2>&1; expect "made, and Hyprland can read it" "$? $(grep -c 'hl.bind(' "$HYPRLAND_CONFIG" | sed 's/^[1-9].*/binds/')" "0 binds"; grep -iE "error" "$TEST_DIR/verified" | head -3
expect "a quiet start, the bar and its keys" "$(grep -c 'no_update_news = true\|force_default_wallpaper = 0\|disable_hyprland_logo   = true\|^    hl.exec_cmd("ostrobar")\|keys/hyprland.lua' "$HYPRLAND_CONFIG")" 5
expect "the launcher as its menu, the clipboard and the input method" "$(grep -c '^local menu .*"ostrobar launcher toggle"\|--watch cliphist store\|wayland;fcitx\|"fcitx5 -d"' "$HYPRLAND_CONFIG"), $(grep -c "^db-path $XDG_RUNTIME_DIR/" "$TEST_DIR/config/cliphist/config")" "5, 1"
expect "recorded from now on" "$(pgrep -fc '^wl-paste .*cliphist store')" 2; pkill -f '^wl-paste .*cliphist store'
expect "the keyboard is the system's" "$(sed -n 's/^ *kb_layout *= *"\([^"]*\)".*/\1/p' "$HYPRLAND_CONFIG")" "$(localectl status | sed -n 's/^ *X11 Layout: *//p' | grep -v unset | grep . || awk -v keymap="$(localectl status | sed -n 's/^ *VC Keymap: *//p')" '$1 == keymap { print $2; is_found = 1 } END { if (!is_found) print "us" }' /usr/share/systemd/kbd-model-map)"
expect "the login screen in the bar's look" "$(sed -n 's/^Current=//p' /etc/sddm.conf.d/ostrobar.conf), $(stat -c %U /usr/share/sddm/themes/ostrobar/Main.qml /var/lib/ostrobar-sddm | paste -sd' ')" "ostrobar, root $USER"
expect "the config by hand" "$(grep -ac 'there is no ⚙ on your bar\|Later, by hand' "$TEST_DIR/setup-output")" 2
made_config_count() { ls "$HYPRLAND_CONFIG" "$CONFIG" "$TEST_DIR/config/cliphist/config" 2>/dev/null | wc -l; }; expect "the three configs that the set-up made are there" "$(made_config_count)" 3
run_setup --undo; expect "'setup --undo' removes the Hyprland config that it made" "$(made_config_count)" 0

login_screen_file_count() { ls -d /etc/sddm.conf.d/ostrobar.conf /var/lib/ostrobar-sddm 2>/dev/null | wc -l; }; expect "the login screen's files are there" "$(login_screen_file_count)" 2
sudo /usr/share/ostrobar/theming/apps/sddm/install.sh --remove >/dev/null; expect "the login screen as it was" "$(login_screen_file_count)" 0

echo "== removed"
installed_path_count() { ls -d /usr/lib/ostrobar /usr/share/ostrobar /usr/bin/ostrobar 2>/dev/null | wc -l; }; expect "the installed folders and the program are there" "$(installed_path_count)" 3
sudo pacman --noconfirm -Rn ostrobar ostrobar-clock ostrobar-launcher ostrobar-lockkey >/dev/null 2>&1
expect "no folder or program is left when the packages are removed" "$(installed_path_count)" 0
# Hyprland in the VM uses Super+B already. The packages have no Bibata, and only the user's own desktop fetches it.
finish 'Super\+a is not in use, so you can use it for bar\.toggleKeyboard' 'Super\+b, for bar\.toggleKeyboard, already runs exec_cmd' 'cursor: Bibata.s SVGs aren.t there' 'The pill "battery" isn.t installed'
