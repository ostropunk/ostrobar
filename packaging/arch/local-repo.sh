#!/bin/sh
# Builds the packages from the committed main of ~/src/ostrobar-rs (OSTROBAR_REPO: another checkout) into a local pacman
# repository, so `sudo pacman -Syu` installs and updates them like any other. The repository (OSTROBAR_PACMAN_REPO, else
# /srv/pacman/ostrobar) is made once: docs/how-to/install.md. Built in ~/.cache/ostrobar-pkg, so the next time only what's changed is.
# What's given goes to makepkg: --nocheck.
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
# (makepkg's copies of another checkout: it won't have those; what's built, in src/target, stays)
from="file://${OSTROBAR_REPO:-$HOME/src/ostrobar-rs}"
[ ! -d ostrobar-rs ] || [ "$(git -C ostrobar-rs config remote.origin.url)" = "$from" ] || rm -rf ./ostrobar-rs ./src/ostrobar-rs
PKGDEST="$REPO" makepkg -f --noconfirm "$@"
# (the list made anew: a pill that's gone isn't in it any more, nor the packages before)
rm -f "$REPO"/ostrobar.db* "$REPO"/ostrobar.files*
version=$(sed -n 's/^pkgver=//p' PKGBUILD)
release=$(sed -n 's/^pkgrel=//p' PKGBUILD)
for old in "$REPO"/ostrobar-rs*.pkg.tar.zst; do
    case $old in *"-$version-$release-"*) ;; *) rm -f "$old" ;; esac
done
repo-add -q "$REPO/ostrobar.db.tar.zst" "$REPO"/ostrobar-rs*.pkg.tar.zst
echo "In the repository: $version. Install or update: sudo pacman -Syu"
