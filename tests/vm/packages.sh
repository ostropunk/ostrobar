# bash tests/vm/packages.sh: the packages built as they will be, a few of them installed, the bar run from /usr, and set up by `ostrobar-rs setup`. They're removed afterwards.
BIN=/usr/bin/ostrobar-rs
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
P="sudo pacman --config $T/pacman.conf --noconfirm"
# (the set-up starts the bar, the wallpaper and the clipboard's history: left running, they'd be in the next test)
trap 'end 2>/dev/null; pkill -x ostrobar-rs; pkill -x hyprpaper; pkill -f "^wl-paste .*cliphist store"; [ ! -f "$T/pacman.before" ] || sudo cp "$T/pacman.before" /etc/pacman.conf; sudo pacman --noconfirm -Rn $(pacman -Qq | grep "^ostrobar-rs") >/dev/null 2>&1; rm -rf "${T:?}"; sudo rm -rf "${OWN_REPO:?}"' EXIT
# (pacman reads it as a user of its own)
OWN_REPO=$(sudo mktemp -d /srv/ostrobar-test.XXXX); sudo chown "$USER" "$OWN_REPO"; chmod 755 "$OWN_REPO"

echo "== built"
mkdir "$T/src"; (cd "$REPO" && tar --exclude=./target --exclude=./theming/cursor --exclude=./.git -cf - .) | tar -xf - -C "$T/src"
(cd "$T/src" && git init -q -b main && git add -A && git -c user.name=test -c user.email=test@localhost commit -qm test)
OSTROBAR_REPO=$T/src OSTROBAR_PACMAN_REPO=$OWN_REPO timeout 1500 bash "$T/src/packaging/arch/local-repo.sh" --nocheck >"$T/build" 2>&1 || { grep -E "^error|ERROR" -A8 "$T/build" | head -40; tail -5 "$T/build"; echo "1 failed"; exit 1; }
grep -E "WARNING" "$T/build" | sort | uniq -c | head -5; du -sh "$OWN_REPO" | cut -f1
ok "one for each pill, and the bar's" "$(ls "$OWN_REPO"/*.pkg.tar.zst | wc -l)" "$(($(ls -d "$REPO"/pills/*/Cargo.toml | wc -l) - 1))"

echo "== installed"
{ cat /etc/pacman.conf; printf '\n[ostrobar]\nSigLevel = Optional TrustAll\nServer = file://%s\n' "$OWN_REPO"; } >"$T/pacman.conf"
timeout 600 $P -Sy --needed ostrobar-rs ostrobar-rs-clock ostrobar-rs-lockkey >"$T/install" 2>&1 || { tail -15 "$T/install"; BAD=$((BAD + 1)); }
ok "three of them" "$(pacman -Qq | grep '^ostrobar-rs' | paste -sd' ')" "ostrobar-rs ostrobar-rs-clock ostrobar-rs-lockkey"
ok "what a pill needs came along" "$(pacman -Qq pipewire sound-theme-freedesktop 2>/dev/null | paste -sd' ')" "pipewire sound-theme-freedesktop"
ok "nothing in it names where it was built" "$(grep -rlF "$T" /usr/share/ostrobar-rs | wc -l)" 0
ok "the list of all pills" "$(python3 -c 'import json; d = json.load(open("/usr/share/ostrobar-rs/pills.json")); print(d["mail"]["package"], d["clock"]["title"]["sv"])')" "ostrobar-rs-mail Klocka"
ok "the crates' licences" "$(grep -c 'tiny-skia' /usr/share/licenses/ostrobar-rs/crates.txt | sed 's/[1-9][0-9]*/yes/')" yes
ok "every file's everybody's to read" "$(find /usr/share/ostrobar-rs /usr/lib/ostrobar-rs ! -perm -o=r | wc -l)" 0

echo "== run"
config <<<'{ "theme": "nord/dark", "bar": { "left": ["clock", "lockKey"], "right": ["battery", "settings"] } }'
cd /; begin; shot Virtual-1 installed
ok "the pills are those in /usr" "$(for p in $(pgrep -P $BAR -f ostrobar-; pgrep -f '^/usr/lib/ostrobar-rs/ostrobar-'); do readlink /proc/$p/exe; done | sort -u | grep -c '^/usr/lib/ostrobar-rs/ostrobar-')" 3
ok "one that isn't installed is said, with its package" "$(o config problems | grep -c ostrobar-rs-battery)" 1
timeout 300 $P -S ostrobar-rs-battery >>"$T/install" 2>&1; sleep 4
ok "installed meanwhile, it comes" "$(pgrep -f '^/usr/lib/ostrobar-rs/ostrobar-battery' | wc -l), $(o config problems | grep -c battery)" "1, 0"
o settings section theme; sleep 1; ok "⚙ opens" "$(open | grep -c full)" 1; shot Virtual-1 settings; o settings close
o theme set gruvbox/light >/dev/null; sleep 1; ok "its themes" "$(o theme get)" gruvbox/light
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "WARNING|CRITICAL|panick|^error|found" "$LOG" | cut -c1-160 | head -5

echo "== set up"
end; sudo pacman --noconfirm -Rn ostrobar-rs-clock ostrobar-rs-lockkey ostrobar-rs-battery >/dev/null 2>&1; rm -f "$CONFIG" "$T/state/ostrobar-rs/now.json"
# (the set-up asks the system's own pacman)
sudo cp /etc/pacman.conf "$T/pacman.before"; sudo cp "$T/pacman.conf" /etc/pacman.conf
mkdir -p "$T/config/hypr"; LUA=$T/config/hypr/hyprland.lua
printf 'hl.on("hyprland.start", function ()\n    hl.exec_cmd("waybar")\nend)' >"$LUA"; cp "$LUA" "$T/lua.before"
set_up() { LANG=C.UTF-8 timeout 900 python3 "$REPO/tests/vm/answers.py" "$T/answers" ostrobar-rs setup "$@" >"$T/said" 2>&1 || { tail -5 "$T/said"; BAD=$((BAD + 1)); }; }
number() { tr -d '\r' <"$T/said" | sed -n "/$1/,\$p" | grep -m1 " $2" | awk '{print $1}'; }
: >"$T/answers"; set_up --dry-run
ok "tried: nothing's changed" "$([ -e "$CONFIG" ] && echo a config) $(cmp "$LUA" "$T/lua.before" && echo same) $(pacman -Qq | grep -c '^ostrobar-rs')" " same 1"
{ printf 'pills on the bar.*Numbers\tn\npills on the bar.*None chosen\t%s\n' "$(number '1. The pills' Clock) $(number '1. The pills' 'Lock key') $(number '1. The pills' Settings)"
  printf 'theme:.*number\t%s\n' "$(number '2. The apps' nord/dark)"; printf 'arrows too\ty\nComment it out\ty\nStart the bar\tn\nUse it\tn\n'; } >"$T/answers"
set_up; grep -a "never asked" "$T/said"
ok "the packages came" "$(pacman -Qq | grep '^ostrobar-rs' | paste -sd' ')" "ostrobar-rs ostrobar-rs-clock ostrobar-rs-lockkey"
ok "the config" "$(python3 -c 'import json, re, sys; d = json.loads(re.sub(r"^\s*//.*", "", open(sys.argv[1]).read(), flags=re.M)); print(d["theme"], d["keyboardVim"], d["bar"]["right"])' "$CONFIG")" "nord/dark True [{'session': [{'lockKey': {'key': 'num'}}, {'lockKey': {'key': 'caps'}}, 'settings']}]"
ok "Hyprland's: no waybar, and the bar" "$(grep -c '^    -- hl.exec_cmd("waybar")' "$LUA"), $(grep -c '^    hl.exec_cmd("ostrobar-rs")' "$LUA")" "1, 1"
Hyprland --verify-config -c "$LUA" >"$T/verified" 2>&1; ok "Hyprland can read it" "$?" 0; grep -iE "error" "$T/verified" | head -3
ok "Hyprland and the terminal read the theme" "$(grep -c '/theme/hyprland.lua\|"ostrobar-cursor"' "$LUA"), $(grep -c '/theme/kitty.conf' "$T/config/kitty/kitty.conf")" "3, 1"
begin; shot Virtual-1 set-up
ok "those files are there" "$(sed -n 's/^include //p' "$T/config/kitty/kitty.conf" | xargs ls | wc -l), $(ls "$T/state/ostrobar-rs/theme/hyprland.lua" | wc -l)" "1, 1"
# (the VM's own Hyprland has Super+B already: the bar says so)
ok "the bar runs as it was set up" "$(o theme get) $(pgrep -f '^/usr/lib/ostrobar-rs/ostrobar-' | wc -l) $(o config problems | grep -vc '^keys.json\|^none$')" "nord/dark 3 0"
ok "its keys are where the line says" "$([ -s "$T/state/ostrobar-rs/keys/hyprland.lua" ] && grep -c "keys/hyprland.lua" "$LUA")" 1
printf 'Use it\tn\n' >"$T/answers"; set_up
ok "once more: nothing to do" "$(grep -ac 'nothing to change\|packages are installed\|at login already\|loads the bar\|bar is running' "$T/said")" 5
end; set_up --undo
ok "taken back" "$(cmp "$LUA" "$T/lua.before" && echo same) $(ls "$CONFIG" "$T/config/kitty/kitty.conf" 2>/dev/null | wc -l)" "same 0"

echo "== a system where Hyprland was never started"
rm -f "$LUA"
: >"$T/answers"; set_up --dry-run
ok "tried: it isn't made" "$([ -e "$LUA" ] && echo made)" ""
{ printf 'pills on the bar.*Numbers\tn\npills on the bar.*None chosen\t%s\n' "$(number '1. The pills' Clock) $(number '1. The pills' Launcher)"; printf 'Make it\ty\nUse it\ty\nWhich editor\t3\n'; } >"$T/answers"
set_up; grep -a "never asked" "$T/said"
Hyprland --verify-config -c "$LUA" >"$T/verified" 2>&1; ok "made, and Hyprland can read it" "$? $(grep -c 'hl.bind(' "$LUA" | sed 's/^[1-9].*/binds/')" "0 binds"; grep -iE "error" "$T/verified" | head -3
ok "a quiet start, the bar and its keys" "$(grep -c 'no_update_news = true\|force_default_wallpaper = 0\|disable_hyprland_logo   = true\|^    hl.exec_cmd("ostrobar-rs")\|keys/hyprland.lua' "$LUA")" 5
ok "the launcher as its menu, the clipboard and the input method" "$(grep -c '^local menu .*"ostrobar-rs launcher toggle"\|--watch cliphist store\|wayland;fcitx\|"fcitx5 -d"' "$LUA"), $(grep -c "^db-path $XDG_RUNTIME_DIR/" "$T/config/cliphist/config")" "5, 1"
ok "recorded from now on" "$(pgrep -fc '^wl-paste .*cliphist store')" 2; pkill -f '^wl-paste .*cliphist store'
ok "the keyboard is the system's" "$(sed -n 's/^ *kb_layout *= *"\([^"]*\)".*/\1/p' "$LUA")" "$(localectl status | sed -n 's/^ *X11 Layout: *//p' | grep -v unset | grep . || awk -v k="$(localectl status | sed -n 's/^ *VC Keymap: *//p')" '$1 == k { print $2; f = 1 } END { if (!f) print "us" }' /usr/share/systemd/kbd-model-map)"
ok "the login screen in the bar's look" "$(sed -n 's/^Current=//p' /etc/sddm.conf.d/ostrobar.conf), $(stat -c %U /usr/share/sddm/themes/ostrobar/Main.qml /var/lib/ostrobar-sddm | paste -sd' ')" "ostrobar, root $USER"
ok "the config by hand" "$(grep -ac 'Your settings, by hand\|Later, by hand' "$T/said")" 2
set_up --undo; ok "taken back" "$(ls "$LUA" "$CONFIG" "$T/config/cliphist/config" 2>/dev/null | wc -l)" 0

sudo /usr/share/ostrobar-rs/theming/apps/sddm/install.sh --remove >/dev/null; ok "the login screen as it was" "$(ls -d /etc/sddm.conf.d/ostrobar.conf /var/lib/ostrobar-sddm 2>/dev/null | wc -l)" 0

echo "== removed"
sudo pacman --noconfirm -Rn ostrobar-rs ostrobar-rs-clock ostrobar-rs-launcher ostrobar-rs-lockkey >/dev/null 2>&1
ok "nothing's left" "$(ls -d /usr/lib/ostrobar-rs /usr/share/ostrobar-rs /usr/bin/ostrobar-rs 2>/dev/null | wc -l)" 0
echo "$BAD failed"
