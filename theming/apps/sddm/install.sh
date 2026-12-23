#!/bin/sh
# Installs ostrobar's login screen, which is a theme for SDDM, and lets the bar change its colours. Run it with sudo:
#
#   sudo theming/apps/sddm/install.sh            install (again, after it changes)
#   sudo theming/apps/sddm/install.sh --remove   remove everything again
#
# It does three things:
#   - It copies the theme, which is in ostrobar/ here, to /usr/share/sddm/themes/ostrobar. That folder belongs
#     to root, so that SDDM never runs anything from a home folder.
#   - It creates /var/lib/ostrobar-sddm, which belongs to you. The bar writes its colours (theme.conf.user) and
#     wallpaper there, where SDDM can read them. The theme's own theme.conf.user is a link to that file.
#   - It chooses the theme in /etc/sddm.conf.d/ostrobar.conf. A theme in /etc/sddm.conf would be used instead,
#     so that line is commented out. The file is first copied to /etc/sddm.conf.ostrobar.
#
# --remove removes all of that and restores /etc/sddm.conf.
set -eu
[ "$(id -u)" = 0 ] || { echo "run it with sudo" >&2; exit 1; }
theme=/usr/share/sddm/themes/ostrobar
state=/var/lib/ostrobar-sddm
conf=/etc/sddm.conf.d/ostrobar.conf
main=/etc/sddm.conf

if [ "${1:-}" = "--remove" ]; then
    rm -rf "$theme" "$state"
    rm -f "$conf"
    [ -f "$main.ostrobar" ] && mv "$main.ostrobar" "$main"
    echo "removed; the login screen is SDDM's own (or the one /etc/sddm.conf names) from the next start"
    exit 0
fi

user="${SUDO_USER:-}"
[ -n "$user" ] && [ "$user" != root ] || { echo "run it with sudo as yourself (SUDO_USER is the one whose bar themes it)" >&2; exit 1; }
src=$(dirname "$(readlink -f "$0")")/ostrobar
# Only accept plain files. A link could make root copy something else.
for f in Main.qml metadata.desktop theme.conf; do
    if [ -L "$src/$f" ] || [ ! -f "$src/$f" ]; then echo "$src/$f: not a plain file, stopping" >&2; exit 1; fi
done
install -d -m755 -o root -g root "$theme" /etc/sddm.conf.d
install -m644 -o root -g root "$src/Main.qml" "$src/metadata.desktop" "$src/theme.conf" "$theme/"
install -d -m755 -o "$user" -g "$(id -gn "$user")" "$state"
[ -e "$state/theme.conf.user" ] || install -m644 -o "$user" -g "$(id -gn "$user")" /dev/null "$state/theme.conf.user"
ln -sfn "$state/theme.conf.user" "$theme/theme.conf.user"
printf '# ostrobar'"'"'s login screen (theming/apps/sddm/install.sh)\n[Theme]\nCurrent=ostrobar\n' > "$conf"
# SDDM would use Current= in /etc/sddm.conf before the one in conf.d, so comment it out, and keep a copy of the file.
if [ -f "$main" ] && grep -q '^[[:space:]]*Current[[:space:]]*=' "$main"; then
    [ -f "$main.ostrobar" ] || cp -p "$main" "$main.ostrobar"
    sed -i 's/^\([[:space:]]*Current[[:space:]]*=.*\)/# \1   (ostrobar'"'"'s theme instead: \/etc\/sddm.conf.d\/ostrobar.conf)/' "$main"
fi
echo "installed: the login screen is ostrobar's from the next start (the bar fills in its theme)"
