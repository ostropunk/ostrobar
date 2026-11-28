#!/bin/sh
# Install ostrobar's login screen (an SDDM theme) and let the bar keep it in its theme. Run with sudo:
#
#   sudo ~/.config/quickshell/ostrobar/theming/apps/sddm/install.sh            install (again, after it changes)
#   sudo ~/.config/quickshell/ostrobar/theming/apps/sddm/install.sh --remove   take it all out
#
# commands/install.py offers it (themeApps "sddm"). It
#   - copies the theme (ostrobar/ here) to /usr/share/sddm/themes/ostrobar, root's: SDDM runs nothing
#     from a home folder
#   - makes /var/lib/ostrobar-sddm, owned by you (the one who ran sudo): the bar writes its theme's
#     values (theme.conf.user) and wallpaper there, which SDDM can read; the theme's theme.conf.user
#     is a link to it
#   - chooses the theme: /etc/sddm.conf.d/ostrobar.conf. A theme named in /etc/sddm.conf would win
#     over that: its line is commented out (a copy of the file is kept as /etc/sddm.conf.ostrobar)
# --remove takes all of that out and puts /etc/sddm.conf back.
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
# plain files only: a link here could make root copy something else
for f in Main.qml metadata.desktop theme.conf; do
    if [ -L "$src/$f" ] || [ ! -f "$src/$f" ]; then echo "$src/$f: not a plain file, stopping" >&2; exit 1; fi
done
install -d -m755 -o root -g root "$theme" /etc/sddm.conf.d
install -m644 -o root -g root "$src/Main.qml" "$src/metadata.desktop" "$src/theme.conf" "$theme/"
install -d -m755 -o "$user" -g "$(id -gn "$user")" "$state"
[ -e "$state/theme.conf.user" ] || install -m644 -o "$user" -g "$(id -gn "$user")" /dev/null "$state/theme.conf.user"
ln -sfn "$state/theme.conf.user" "$theme/theme.conf.user"
printf '# ostrobar'"'"'s login screen (theming/apps/sddm/install.sh)\n[Theme]\nCurrent=ostrobar\n' > "$conf"
# a [Theme] Current= in /etc/sddm.conf wins over conf.d: commented out, the file kept as it was
if [ -f "$main" ] && grep -q '^[[:space:]]*Current[[:space:]]*=' "$main"; then
    [ -f "$main.ostrobar" ] || cp -p "$main" "$main.ostrobar"
    sed -i 's/^\([[:space:]]*Current[[:space:]]*=.*\)/# \1   (ostrobar'"'"'s theme instead: \/etc\/sddm.conf.d\/ostrobar.conf)/' "$main"
fi
echo "installed: the login screen is ostrobar's from the next start (the bar fills in its theme)"
