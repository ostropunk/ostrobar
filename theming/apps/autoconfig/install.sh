#!/bin/sh
# Lets Firefox, Zen, Floorp and Waterfox follow the bar's colours while they run. It installs an autoconfig
# file, ostrobar.cfg. LibreWolf isn't supported, because it already has an autoconfig file and can only have one.
# Run it with sudo:
#
#   sudo theming/apps/autoconfig/install.sh            install (again, after it changes)
#   sudo theming/apps/autoconfig/install.sh --remove   remove everything again
#
# `ostrobar setup` offers to run this if one of the browsers is to follow the theme. It works with the packages
# on Arch: firefox (in /usr/lib/firefox), and from the AUR zen-browser-bin (/opt/zen-browser-bin), floorp-bin
# (/usr/lib/floorp) and waterfox-bin (/opt/waterfox). It doesn't work with a Flatpak, a snap or another build.
#
# The files are copied to /usr/local/share/ostrobar-autoconfig, which belongs to root, and from there to the
# browsers' folders. A pacman hook in /etc/pacman.d/hooks does that again when a browser is updated. It only uses
# root's copy, so root never reads anything from a home folder later on. Restart the browser afterwards.
set -eu
[ "$(id -u)" = 0 ] || { echo "run it with sudo" >&2; exit 1; }
lib=/usr/local/share/ostrobar-autoconfig
hook=/etc/pacman.d/hooks/ostrobar-autoconfig.hook
browsers="/usr/lib/firefox /opt/zen-browser-bin /usr/lib/floorp /opt/waterfox"

# Remove the files of an older version, which was only for Zen.
rm -f /etc/pacman.d/hooks/ostrobar-zen.hook
rm -rf /usr/local/share/ostrobar-zen

if [ "${1:-}" = "--remove" ]; then
    rm -f "$hook"
    for b in $browsers; do rm -f "$b/defaults/pref/ostrobar-autoconfig.js" "$b/ostrobar.cfg"; done
    rm -rf "$lib"
    echo "removed; restart the browsers"
    exit 0
fi

src=$(dirname "$(readlink -f "$0")")
# Only accept plain files. A link could make root copy something else.
for f in ostrobar.cfg autoconfig.js put-in.sh ostrobar-autoconfig.hook; do
    if [ -L "$src/$f" ] || [ ! -f "$src/$f" ]; then echo "$src/$f: not a plain file, stopping" >&2; exit 1; fi
done
install -d -m755 -o root -g root "$lib" /etc/pacman.d/hooks
install -m644 -o root -g root "$src/ostrobar.cfg" "$src/autoconfig.js" "$lib/"
install -m755 -o root -g root "$src/put-in.sh" "$lib/"
install -m644 -o root -g root "$src/ostrobar-autoconfig.hook" "$hook"
"$lib/put-in.sh"
echo "installed (sha256):"
sha256sum "$lib/ostrobar.cfg" "$lib/autoconfig.js" "$lib/put-in.sh" "$hook"
echo "restart the browsers"
