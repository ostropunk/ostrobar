#!/bin/sh
# Lets the bar press Num Lock and Caps Lock on your keyboards when you click on the pill. Run it with sudo:
#
#   sudo sh install.sh            set it up
#   sudo sh install.sh --remove   remove everything again
#
# `ostrobar setup` offers to run this when the pill is on the bar. Without it, the pill only shows whether the keys are on.
#
# It does two things:
#   - It creates the group "ostrobar-keys" and adds you to it, which works from your next login.
#   - It adds a udev rule that lets the group WRITE to the keyboards' event devices, but never read them. The bar can then
#     press the keys, but can't see what you type.
#
# Any program that you run can then press keys on your keyboards. That is about as much as /dev/uinput allows on systems where
# you have access to it.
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
