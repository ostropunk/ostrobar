#!/bin/sh
# Let the bar switch Num Lock and Caps Lock (the lockKey pills, a click). Run with sudo:
#
#   sudo ~/.config/quickshell/ostrobar/pills/lockKey/install.sh            set it up
#   sudo ~/.config/quickshell/ostrobar/pills/lockKey/install.sh --remove   take it all out
#
# commands/install.py offers it when the bar has a lockKey pill. It
#   - makes the group "ostrobar-keys" and puts you (the one who ran sudo) in it; it counts from your
#     next login
#   - adds a udev rule (/etc/udev/rules.d/70-ostrobar-keys.rules): that group may WRITE to keyboards'
#     event devices, never read them. The bar presses Caps/Num Lock there (scripts/lockkeys.py), as if
#     on the keyboard itself; it can't see what you type. (Any program of yours could then press keys
#     on your keyboards: about what /dev/uinput allows where it's open to you.)
# Without it the pills only show the state.
set -eu
# its text in the bar's language (the pill's languages/, through elements/scripts/language.py: under sudo
# it reads the language from the config of whoever ran sudo); English when python isn't there
here=$(dirname "$(readlink -f "$0")")
say() { python3 -I "$here/../../elements/scripts/language.py" say "lockKey.install.$1" 2>/dev/null || printf '%s\n' "$2"; }
[ "$(id -u)" = 0 ] || { say need_sudo "run it with sudo" >&2; exit 1; }
group=ostrobar-keys
rule=/etc/udev/rules.d/70-ostrobar-keys.rules

if [ "${1:-}" = "--remove" ]; then
    rm -f "$rule"
    udevadm control --reload
    for d in /dev/input/event*; do setfacl -x "g:$group" "$d" 2>/dev/null || true; done
    getent group "$group" >/dev/null && groupdel "$group"
    say removed "removed: the lock keys only show their state (from your next login)"
    exit 0
fi

user="${SUDO_USER:-}"
[ -n "$user" ] && [ "$user" != root ] || { say need_sudo_user "run it with sudo as yourself (SUDO_USER is the one who may switch them)" >&2; exit 1; }
command -v setfacl >/dev/null || { say setfacl_missing "setfacl is missing (package acl)" >&2; exit 1; }
getent group "$group" >/dev/null || groupadd --system "$group"
usermod -aG "$group" "$user"
cat > "$rule" <<EOF
# ostrobar (pills/lockKey/install.sh): the group $group may write to keyboards (press Caps/Num Lock
# from the bar), never read them. sudo pills/lockKey/install.sh --remove takes this out.
ACTION=="add|change", SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_KEYBOARD}=="1", RUN+="/usr/bin/setfacl -m g:$group:w \$env{DEVNAME}"
EOF
chmod 644 "$rule"
udevadm control --reload
udevadm trigger --subsystem-match=input --action=change
say done "done: from your next login a click on a lock-key pill switches it"
