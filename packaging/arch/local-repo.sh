#!/bin/sh
# Builds the Arch packages and puts them in a local pacman repository, so that `sudo pacman -Syu` installs and updates them
# like any others. It builds what is committed on main in ~/src/ostrobar. Set OSTROBAR_REPO to use another copy.
#
# The pacman repository is in /srv/pacman/ostrobar, or where OSTROBAR_PACMAN_REPO says. docs/how-to/install.md explains how to
# create it. The build is kept in ~/.cache/ostrobar-pkg, so that only what has changed is built the next time.
#
# Arguments such as --nocheck are passed on to makepkg.
set -e
REPO=${OSTROBAR_PACMAN_REPO:-/srv/pacman/ostrobar}
HERE=$(dirname "$(readlink -f "$0")")
BUILD=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar-pkg
[ -d "$REPO" ] && [ -w "$REPO" ] || {
    echo "$REPO is missing or not yours: docs/how-to/install.md" >&2
    exit 1
}
mkdir -p "$BUILD"
cp "$HERE/PKGBUILD" "$BUILD/"
cd "$BUILD"
# makepkg refuses to use its copy of the source if it came from somewhere else, so remove it. What is built in src/target stays.
source_url="file://${OSTROBAR_REPO:-$HOME/src/ostrobar}"
[ ! -d ostrobar ] || [ "$(git -C ostrobar config remote.origin.url)" = "$source_url" ] || rm -rf ./ostrobar ./src/ostrobar
PKGDEST="$REPO" makepkg -f --noconfirm "$@"
# Create the list again, so that it doesn't have old packages or pills that have been removed.
rm -f "$REPO"/ostrobar.db* "$REPO"/ostrobar.files*
version=$(sed -n 's/^pkgver=//p' PKGBUILD)
release=$(sed -n 's/^pkgrel=//p' PKGBUILD)
for package_file in "$REPO"/ostrobar*.pkg.tar.zst; do
    case $package_file in *"-$version-$release-"*) ;; *) rm -f "$package_file" ;; esac
done
repo-add -q "$REPO/ostrobar.db.tar.zst" "$REPO"/ostrobar*.pkg.tar.zst
echo "In the repository: $version. Install or update: sudo pacman -Syu"
