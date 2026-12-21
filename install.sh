#!/usr/bin/env bash
# ostrobar's installer, one file for any Linux with Hyprland:
#
#   curl -fsSLO https://raw.githubusercontent.com/ostropunk/ostrobar/main/install.sh && bash install.sh
#
#   bash install.sh               install, or update to what's on GitHub now; then `ostrobar setup`
#   bash install.sh --no-setup    without the set-up
#   bash install.sh --uninstall   take the bar out (your config and what the set-up changed stay; `ostrobar setup --undo` first)
#
# It installs what building needs with the system's package manager (pacman, dnf, apt, zypper, xbps), builds the bar and all
# its pills from the source, and copies them to /usr/local (PREFIX=… for another place): asks for sudo for those two. Rust: the
# system's if it's new enough, else one of its own in ~/.cache/ostrobar-install. The font, if it's missing: to ~/.local/share/fonts.
# NixOS: the bar's flake, in your profile (`nix profile`); docs/how-to/install.md has the line for your configuration.
# Run from a checkout of the repository, it builds that one.
set -euo pipefail

REPO=https://github.com/ostropunk/ostrobar
PREFIX=${PREFIX:-/usr/local}
WORK=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar-install
RUST_NEEDED=1.95
FONT=https://github.com/ryanoasis/nerd-fonts/releases/download/v3.4.0/Hermit.tar.xz   # SIL OFL 1.1
SETUP=yes

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '%s\n' "$*" >&2; exit 1; }

# The bar's font, where fontconfig doesn't have it
font() {
    command -v fc-list >/dev/null && ! fc-list | grep -q 'Hurmit Nerd Font' || return 0
    say "The bar's font, Hurmit Nerd Font (SIL OFL 1.1), to ~/.local/share/fonts"
    local fonts=${XDG_DATA_HOME:-$HOME/.local/share}/fonts/hurmit-nerd-font
    mkdir -p "$fonts" && curl -fsSL "$FONT" | tar -xJ -C "$fonts" && fc-cache -f "$fonts" >/dev/null
}

case ${1:-} in
    "") ;;
    --no-setup) SETUP=no ;;
    --uninstall) UNINSTALL=yes ;;
    *) sed -n '2,13p' "$0"; exit 2 ;;
esac
[ "$(id -u)" != 0 ] || fail "Run it as yourself, not as root: it asks for sudo where it needs it."

# A checkout: this file beside Cargo.toml
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[ -f "$HERE/Cargo.toml" ] && [ -d "$HERE/pills" ] && SOURCE=$HERE || SOURCE=

if [ -e /etc/NIXOS ]; then
    nix() { command nix --extra-experimental-features 'nix-command flakes' "$@"; }
    flake=${SOURCE:-github:ostropunk/ostrobar}
    if [ "${UNINSTALL:-}" ]; then
        nix profile remove ostrobar
        exit
    fi
    say "NixOS: the bar's flake, into your profile"
    if nix profile list 2>/dev/null | grep -q '^Name: *ostrobar'; then
        nix profile upgrade ostrobar
    else
        nix profile install "$flake"
    fi
    font
    [ "$SETUP" = no ] || exec ostrobar setup
    exit
fi

if [ "${UNINSTALL:-}" ]; then
    say "Taking ostrobar out of $PREFIX"
    sudo rm -rf "$PREFIX/lib/ostrobar" "$PREFIX/share/ostrobar" "$PREFIX/share/licenses/ostrobar" \
        "$PREFIX/share/bash-completion/completions/ostrobar" "$PREFIX/bin/ostrobar"
    echo "Done. Left: your config (~/.config/ostrobar), its state (~/.local/state/ostrobar), and the lines the set-up wrote."
    exit
fi

# What building needs, by the system's package manager
if command -v pacman >/dev/null; then
    deps=(base-devel git curl python gtk4 gtk4-layer-shell libnotify libsecret wl-clipboard xdg-utils)
    install=(sudo pacman -Syu --needed)   # (with the system up to date, as Arch wants)
elif command -v dnf >/dev/null; then
    deps=(gcc git curl python3 pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel libnotify libsecret wl-clipboard xdg-utils)
    install=(sudo dnf install)
elif command -v apt-get >/dev/null; then
    deps=(build-essential git curl ca-certificates python3 pkg-config libgtk-4-dev libgtk4-layer-shell-dev libnotify-bin
        libsecret-tools wl-clipboard xdg-utils)
    install=(sudo apt-get install)
    sudo apt-get update -q   # (a fresh system's lists are empty)
elif command -v zypper >/dev/null; then
    deps=(gcc git curl python3 pkg-config gtk4-devel gtk4-layer-shell-devel libnotify-tools libsecret-tools wl-clipboard xdg-utils)
    install=(sudo zypper install)
elif command -v xbps-install >/dev/null; then
    deps=(base-devel git curl python3 pkg-config gtk4-devel gtk4-layer-shell-devel libnotify libsecret wl-clipboard xdg-utils)
    install=(sudo xbps-install)
else
    fail "No package manager it knows (pacman, dnf, apt, zypper, xbps). Install by hand: a C compiler, git, curl, python3,
pkg-config, GTK 4 and gtk4-layer-shell with their headers, then run this again."
fi
say "What building it needs: ${deps[*]}"
"${install[@]}" "${deps[@]}" || fail "Those weren't installed. On an older system gtk4-layer-shell may be missing: it's needed."
command -v Hyprland >/dev/null || command -v hyprland >/dev/null ||
    echo "Hyprland isn't installed: the bar is made for it. Install it the way your system does (it needs a recent one)."

# Rust, new enough
version() { "$1" --version 2>/dev/null | awk '{print $2}'; }
newer() { [ "$(printf '%s\n%s\n' "$RUST_NEEDED" "$1" | sort -V | head -1)" = "$RUST_NEEDED" ]; }
if command -v cargo >/dev/null && newer "$(version rustc)"; then
    say "Rust: the system's, $(version rustc)"
else
    export RUSTUP_HOME=$WORK/rustup CARGO_HOME=$WORK/cargo
    if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
        say "Rust: the system's is missing or older than $RUST_NEEDED; one of its own in $WORK"
        mkdir -p "$WORK"
        curl -fsSL https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain stable --no-modify-path
    fi
    "$CARGO_HOME/bin/rustup" -q update stable >/dev/null
    export PATH=$CARGO_HOME/bin:$PATH
fi

# The source
if [ -z "$SOURCE" ]; then
    SOURCE=$WORK/source
    if [ -d "$SOURCE/.git" ]; then
        say "The source: updating it"
        git -C "$SOURCE" fetch -q --depth 1 origin main && git -C "$SOURCE" reset -q --hard FETCH_HEAD
    else
        say "The source: $REPO"
        mkdir -p "$WORK" && git clone -q --depth 1 "$REPO" "$SOURCE"
    fi
fi
cd "$SOURCE"

say "Building the bar and its pills (a few minutes)"
export CARGO_TARGET_DIR=$WORK/target
cargo build --release --locked
out=$CARGO_TARGET_DIR/release
python3 packaging/pills.py catalogue --built >"$out/pills.json"
python3 packaging/licences.py >"$out/crates.txt"

# Laid out as the packages have it (packaging/lay-out.sh), first in a folder of its own, then copied in one go
say "Installing to $PREFIX (asks for sudo)"
stage=$WORK/stage
rm -rf "$stage"
packaging/lay-out.sh "$out" "$stage"
sudo rm -rf "$PREFIX/lib/ostrobar" "$PREFIX/share/ostrobar"
sudo mkdir -p "$PREFIX"
sudo cp -r --no-preserve=ownership "$stage/." "$PREFIX"
rm -rf "$stage"

font

say "ostrobar is installed: $PREFIX/bin/ostrobar"
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "$PREFIX/bin isn't in your PATH: add it, or start it as $PREFIX/bin/ostrobar." ;; esac
[ "$SETUP" = no ] || exec "$PREFIX/bin/ostrobar" setup
