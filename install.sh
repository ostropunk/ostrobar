#!/usr/bin/env bash
# ostrobar's installer, one file for any Linux with Hyprland:
#
#   curl -fsSLO https://raw.githubusercontent.com/ostropunk/ostrobar/main/install.sh && bash install.sh
#
#   bash install.sh               install or update the bar, then start `ostrobar setup`
#   bash install.sh --no-setup    the same, without the set-up
#   bash install.sh --build       build the bar on this computer instead of downloading it ready-built
#   bash install.sh --uninstall   remove the bar (first run `ostrobar setup --undo` to take back what the set-up changed)
#
# It downloads the newest release, checks it, and copies it to /usr/local. Set PREFIX to install it somewhere else.
#
# Missing libraries are installed with the system's package manager: pacman, dnf, apt, zypper or xbps. If a library is too old, it
# is only updated if you say yes. Both need sudo.
#
# If there is no release for your computer, or if you run this in a copy of the repository, the bar is built from the source. That
# needs Rust. If the system has none, or one that is too old, Rust is downloaded to ~/.cache/ostrobar-install.
#
# If the bar's font is missing, it is put in ~/.local/share/fonts. On NixOS, the bar's flake is installed in your profile.
set -euo pipefail
umask 022   # Everyone must be able to read what is installed.

REPO=https://github.com/ostropunk/ostrobar
PREFIX=${PREFIX:-/usr/local}
WORK=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar-install
RELEASE=${OSTROBAR_RELEASE:-$REPO/releases/latest/download}
ARCHIVE=ostrobar-x86_64.tar.gz
RUST_NEEDED=1.98
GTK_NEEDED=4.18
HYPRLAND_NEEDED=0.55
FONT=https://github.com/ryanoasis/nerd-fonts/releases/download/v3.4.0/Hermit.tar.xz   # SIL OFL 1.1
SETUP=yes
BUILD=

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '%s\n' "$*" >&2; exit 1; }
# Asks a question. The answer is no if there is no terminal to ask in.
yes_to() {
    local said=
    [ -t 0 ] && read -rp "$1 [y/N] " said
    [[ $said == [yY]* ]]
}
# Whether the version $1 is $2 or newer.
at_least() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -1)" = "$2" ]; }

# Installs the bar's font, unless fontconfig finds it already.
font() {
    command -v fc-list >/dev/null && [[ $(fc-list) != *"Hurmit Nerd Font"* ]] || return 0
    say "The bar's font, Hurmit Nerd Font (SIL OFL 1.1), to ~/.local/share/fonts"
    local fonts=${XDG_DATA_HOME:-$HOME/.local/share}/fonts/hurmit-nerd-font
    mkdir -p "$fonts" && curl -fsSL "$FONT" | tar -xJ -C "$fonts" && fc-cache -f "$fonts" >/dev/null
}

case ${1:-} in
    "") ;;
    --no-setup) SETUP=no ;;
    --build) BUILD=yes ;;
    --uninstall) UNINSTALL=yes ;;
    *) sed -n '2,9p' "$0"; exit 2 ;;
esac
[ "$(id -u)" != 0 ] || fail "Run it as yourself, not as root: it asks for sudo where it needs it."

# This is a copy of the repository if Cargo.toml is next to this file.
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

# What differs between the package managers:
#   gtk          what the GTK package is called
#   runs         the packages that the bar needs to run
#   builds       the packages that are needed to build it
#   installed    prints the version of a package that is installed, or nothing
#   offered      prints the version of a package that could be installed, or nothing
# LC_ALL=C makes them answer in English, so that the answers can be read here.
common=(libnotify libsecret wl-clipboard xdg-utils)
if command -v pacman >/dev/null; then
    manager=pacman gtk=gtk4 runs=(gtk4 gtk4-layer-shell "${common[@]}") builds=(base-devel git curl python)
    install=(sudo pacman -Syu --needed)   # Arch doesn't support installing something without updating the whole system.
    installed() { LC_ALL=C pacman -Q "$1" 2>/dev/null | awk '{print $2}'; }
    offered() { LC_ALL=C pacman -Si "$1" 2>/dev/null | awk '/^Version/ {print $3; exit}'; }
elif command -v dnf >/dev/null; then
    manager=dnf gtk=gtk4 runs=(gtk4 gtk4-layer-shell "${common[@]}")
    builds=(gcc git curl python3 pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel)
    install=(sudo dnf install)
    installed() { LC_ALL=C rpm -q --whatprovides --qf '%{VERSION}\n' "$1" 2>/dev/null | grep -v ' ' | head -1; }
    offered() { dnf -q repoquery --qf '%{version}\n' "$1" 2>/dev/null | sort -V | tail -1; }
elif command -v apt-get >/dev/null; then
    manager=apt gtk=libgtk-4-1 runs=(libgtk-4-1 libgtk4-layer-shell0 libnotify-bin libsecret-tools wl-clipboard xdg-utils)
    builds=(build-essential git curl ca-certificates python3 pkg-config libgtk-4-dev libgtk4-layer-shell-dev)
    install=(sudo apt-get install)
    installed() { dpkg-query -W -f='${db:Status-Status} ${Version}\n' "$1" 2>/dev/null | awk '$1 == "installed" {print $2; exit}'; }
    offered() { LC_ALL=C apt-cache policy "$1" 2>/dev/null | awk '/Candidate:/ && $2 != "(none)" {print $2}'; }
elif command -v zypper >/dev/null; then
    manager=zypper gtk=libgtk-4-1 runs=(libgtk-4-1 libgtk4-layer-shell0 libnotify-tools secret-tool wl-clipboard xdg-utils)
    builds=(gcc git curl python3 pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel)
    install=(sudo zypper install)
    installed() { LC_ALL=C rpm -q --whatprovides --qf '%{VERSION}\n' "$1" 2>/dev/null | grep -v ' ' | head -1; }
    offered() { LC_ALL=C zypper -q info "$1" 2>/dev/null | awk '/^Version/ {print $3; exit}'; }
elif command -v xbps-install >/dev/null; then
    manager=xbps gtk=gtk4 runs=(gtk4 gtk4-layer-shell "${common[@]}")
    builds=(base-devel git curl python3 pkg-config gtk4-devel gtk4-layer-shell-devel)
    install=(sudo xbps-install -S)
    installed() { xbps-query -p pkgver "$1" 2>/dev/null | sed 's/.*-//'; }
    offered() { xbps-query -R -p pkgver "$1" 2>/dev/null | sed 's/.*-//'; }
else
    fail "This system's package manager isn't one that the script knows (pacman, dnf, apt, zypper, xbps).
Install these yourself: a C compiler, git, curl, python3, pkg-config, and GTK $GTK_NEEDED and gtk4-layer-shell with their
headers. Then download the source from $REPO, run packaging/build.sh ready in it, and copy what's in the
folder ready to $PREFIX."
fi

# If the bar is installed as a package, this would add a second one.
if [ "$(installed ostrobar)" ]; then
    echo "ostrobar is already installed as a package ($(installed ostrobar)). Update it with your package manager instead."
    yes_to "Install a second one in $PREFIX anyway?" || fail "Nothing was changed."
fi

# Installs the packages that are missing, and leaves the others alone.
get() {
    local one missing=()
    for one in "$@"; do [ "$(installed "$one")" ] || missing+=("$one"); done
    [ ${#missing[@]} -gt 0 ] || return 0
    say "Installing with $manager: ${missing[*]}"
    echo "If anything you already have must be updated along with them, $manager lists it and asks first."
    [ -t 0 ] || fail "Run this in a terminal, so that you can answer. The bar wasn't installed."
    "${install[@]}" "${missing[@]}" || :
    # Check again, because some package managers don't report that the user said no.
    for one in "${missing[@]}"; do
        [ "$(installed "$one")" ] || fail "$one wasn't installed, and the bar needs it. The bar wasn't installed."
    done
}

# Check that GTK is new enough before anything is changed. A version can begin with "1:".
[ "$manager" != apt ] || [ "$(offered "$gtk")" ] || sudo apt-get update -q   # On a new system, apt doesn't know of any packages yet.
here=$(installed "$gtk") || :
there=$(offered "$gtk") || :
here=${here#*:} there=${there#*:}
if [ -z "$here" ] && [ "$there" ] && ! at_least "$there" "$GTK_NEEDED"; then
    fail "The bar needs GTK $GTK_NEEDED or newer, and this system only has $there. A newer version of the system is needed.
Nothing was changed."
elif [ "$here" ] && ! at_least "$here" "$GTK_NEEDED"; then
    echo "The bar needs GTK $GTK_NEEDED or newer, and $here is installed."
    if [ "$manager" = pacman ]; then
        fail "Update the whole system first, with sudo pacman -Syu, and then run this again. Nothing was changed."
    elif ! at_least "${there:-0}" "$GTK_NEEDED"; then
        fail "This system has no newer one, so a newer version of the system is needed. Nothing was changed."
    fi
    echo "Other programs use GTK too. If more has to change along with it, $manager shows what, and asks again."
    yes_to "Update $gtk from $here to $there?" || fail "Nothing was changed."
    case $manager in
        zypper) sudo zypper update "$gtk" ;;
        dnf) sudo dnf upgrade "$gtk" ;;
        *) "${install[@]}" "$gtk" ;;
    esac || :   # Whether it worked is checked below.
    here=$(installed "$gtk") || :
    at_least "${here#*:}" "$GTK_NEEDED" || fail "GTK wasn't updated, so the bar wasn't installed."
fi

stage=$WORK/stage
rm -rf "$stage"
mkdir -p "$stage"

# Lists the libraries that the programs in $stage need, and whether they are found.
libraries() { ldd "$stage"/lib/ostrobar/* 2>&1 || :; }

# Downloads the newest release and unpacks it in $stage. Fails if there is none for this computer.
ready_built() {
    local none="There's no ready-built bar for this computer, so it's built here instead." to=$WORK/download one status
    [ "$(uname -m)" = x86_64 ] && getconf GNU_LIBC_VERSION >/dev/null 2>&1 || { echo "$none"; return 1; }
    say "Downloading the bar"
    rm -rf "$to" && mkdir -p "$to"
    for one in "$ARCHIVE.sha256" "$ARCHIVE"; do
        status=0
        curl -fL --progress-bar -o "$to/$one" "$RELEASE/$one" || status=$?
        case $status in
            0) ;;
            22) echo "$none"; return 1 ;;   # curl's code for a file that doesn't exist.
            *) fail "The bar couldn't be downloaded. Nothing was installed. Try again later." ;;
        esac
    done
    (cd "$to" && sha256sum --quiet -c "$ARCHIVE.sha256") ||
        fail "The download is damaged: it isn't the file that was released. Nothing was installed. Try again later."
    tar -xzf "$to/$ARCHIVE" -C "$stage" || fail "The download couldn't be unpacked. Nothing was installed."
    rm -rf "$to"
    # The release was built for a newer system than this one.
    [[ $(libraries) != *GLIBC_*"not found"* ]] || { echo "$none"; return 1; }
}

# Builds the bar into $stage, from this copy of the repository or from the source on GitHub. It needs the packages in $builds.
build() {
    if command -v cargo >/dev/null && at_least "$(rustc --version 2>/dev/null | awk '{print $2}')" "$RUST_NEEDED"; then
        say "Rust: the system's"
    else
        export RUSTUP_HOME=$WORK/rustup CARGO_HOME=$WORK/cargo
        if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
            say "Rust: the system's is missing or older than $RUST_NEEDED, so one of its own goes to $WORK"
            curl -fsSL https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain stable --no-modify-path
        fi
        "$CARGO_HOME/bin/rustup" -q update stable >/dev/null
        export PATH=$CARGO_HOME/bin:$PATH
    fi
    if [ -z "$SOURCE" ]; then
        SOURCE=$WORK/source
        say "Downloading the source"
        if [ -d "$SOURCE/.git" ]; then
            git -C "$SOURCE" fetch -q --depth 1 origin main
            git -C "$SOURCE" reset -q --hard FETCH_HEAD
        else
            git clone -q --depth 1 "$REPO" "$SOURCE"
        fi
    fi
    say "Building the bar and its pills (a few minutes)"
    CARGO_TARGET_DIR=$WORK/target "$SOURCE/packaging/build.sh" "$stage"
}

if [ "$BUILD" ] || [ "$SOURCE" ] || ! ready_built; then
    rm -rf "$stage" && mkdir -p "$stage"
    get "${runs[@]}" "${builds[@]}"
    build
else
    get "${runs[@]}"
fi
# Check this before the installed bar is removed.
missing=$(libraries | awk '/not found/ {print $1}' | sort -u | paste -sd' ')
[ -z "$missing" ] || fail "These libraries are still missing: $missing. The bar wasn't installed."

say "Installing to $PREFIX (asks for your password)"
sudo rm -rf "$PREFIX/lib/ostrobar" "$PREFIX/share/ostrobar"
sudo mkdir -p "$PREFIX"
sudo cp -r --no-preserve=ownership "$stage/." "$PREFIX"
rm -rf "$stage"

font || echo "The font couldn't be downloaded. The bar uses another one until it's installed."

say "ostrobar is installed: $PREFIX/bin/ostrobar"
hyprland=$( (Hyprland --version || hyprland --version) 2>/dev/null | awk '$1 == "Hyprland" {print $2; exit}') || :
if [ -z "$hyprland" ]; then
    echo "The bar needs Hyprland $HYPRLAND_NEEDED or newer, which wasn't found. Install it the way your system does it."
elif [[ $hyprland == [0-9]* ]] && ! at_least "$hyprland" "$HYPRLAND_NEEDED"; then
    echo "The bar needs Hyprland $HYPRLAND_NEEDED or newer, and $hyprland is installed. Update it before you start the bar."
fi
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "$PREFIX/bin isn't in your PATH: add it, or start it as $PREFIX/bin/ostrobar." ;; esac
[ "$SETUP" = no ] || exec "$PREFIX/bin/ostrobar" setup
