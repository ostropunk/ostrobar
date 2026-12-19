#!/bin/sh
# Lets the bar press Num Lock and Caps Lock on your keyboards (a click on the pill). Run with sudo:
#
#   sudo sh install.sh            set it up
#   sudo sh install.sh --remove   take it all out
#
# `ostrobar-rs setup` offers it when the pill is on the bar. It
#   - makes the group "ostrobar-keys" and puts you (the one who ran sudo) in it; it counts from your next login
#   - adds a udev rule: that group may WRITE to keyboards' event devices, never read them. The bar presses the key
#     there, and can't see what you type. (Any program of yours could then press keys on your keyboards: about what
#     /dev/uinput allows where it's open to you.)
# Without it the pill only shows the state.
set -eu
[ "$(id -u)" = 0 ] || { echo "run it with sudo" >&2; exit 1; }
group=ostrobar-keys
rule=/etc/udev/rules.d/70-ostrobar-keys.rules

if [ "${1:-}" = "--remove" ]; then
    rm -f "$rule"
    udevadm control --reload
    for device in /dev/input/event*; do setfacl -x "g:$group" "$device" 2>/dev/null || true; done
    ! getent group "$group" >/dev/null || groupdel "$group"
    echo "removed: from your next login the lock keys only show their state"
    exit 0
fi

user="${SUDO_USER:-}"
[ -n "$user" ] && [ "$user" != root ] || { echo "run it with sudo as yourself (SUDO_USER is the one who may press them)" >&2; exit 1; }
command -v setfacl >/dev/null || { echo "setfacl is missing (package acl)" >&2; exit 1; }
getent group "$group" >/dev/null || groupadd --system "$group"
usermod -aG "$group" "$user"
cat > "$rule" <<EOF
# ostrobar (the lockKey pill's install.sh): the group $group may write to keyboards, never read them.
# Its --remove takes this out.
ACTION=="add|change", SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_KEYBOARD}=="1", RUN+="/usr/bin/setfacl -m g:$group:w \$env{DEVNAME}"
EOF
chmod 644 "$rule"
udevadm control --reload
udevadm trigger --subsystem-match=input --action=change
