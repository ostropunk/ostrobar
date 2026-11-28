#!/bin/sh
# Install ostrobar's autoconfig into Firefox, Zen, Floorp and Waterfox: they load the bar's colours live
# (ostrobar.cfg). Not LibreWolf: it has an autoconfig of its own (one browser takes only one).
# Run with sudo:
#
#   sudo ~/.config/quickshell/ostrobar/theming/apps/autoconfig/install.sh            install (again, after it changes)
#   sudo ~/.config/quickshell/ostrobar/theming/apps/autoconfig/install.sh --remove   take it all out
#
# commands/install.py offers it when one of them follows the theme. For Arch's packages: firefox (in
# /usr/lib/firefox) and the AUR's zen-browser-bin (/opt/zen-browser-bin), floorp-bin (/usr/lib/floorp)
# and waterfox-bin (/opt/waterfox); a Flatpak, a snap or another build isn't covered. Whichever is
# installed gets it.
#
# Copies the files to /usr/local/share/ostrobar-autoconfig (root's), the pacman hook to
# /etc/pacman.d/hooks, and puts them into the browsers' folders. The hook copies only from root's
# copy, so nothing in a home folder is ever read by root later. Restart the browser afterwards.
set -eu
[ "$(id -u)" = 0 ] || { echo "run it with sudo" >&2; exit 1; }
lib=/usr/local/share/ostrobar-autoconfig
hook=/etc/pacman.d/hooks/ostrobar-autoconfig.hook
browsers="/usr/lib/firefox /opt/zen-browser-bin /usr/lib/floorp /opt/waterfox"

# older versions' files, always taken out: under the bar's old name (overbar), and Zen-only (ostrobar-zen)
rm -f /etc/pacman.d/hooks/overbar-zen.hook /opt/zen-browser-bin/defaults/pref/overbar-autoconfig.js /opt/zen-browser-bin/overbar.cfg
rm -f /etc/pacman.d/hooks/ostrobar-zen.hook
rm -rf /usr/local/share/overbar-zen /usr/local/share/ostrobar-zen

if [ "${1:-}" = "--remove" ]; then
    rm -f "$hook"
    for b in $browsers; do rm -f "$b/defaults/pref/ostrobar-autoconfig.js" "$b/ostrobar.cfg"; done
    rm -rf "$lib"
    echo "removed; restart the browsers"
    exit 0
fi

src=$(dirname "$(readlink -f "$0")")
# plain files only: a link here could make root copy something else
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
