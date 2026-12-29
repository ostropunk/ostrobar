#!/usr/bin/env bash
# Copies ostrobar's files to where they are installed. The programs go to lib/ostrobar, with a link to the bar in bin, and the
# rest to share/ostrobar. The Arch packages, install.sh and Nix all use this script, so it alone decides where each file goes.
#
#   packaging/lay-out.sh BUILT ROOT            the bar and every pill
#   packaging/lay-out.sh BUILT ROOT bar        the bar, its tools, the settings pill and what they share (the Arch package ostrobar)
#   packaging/lay-out.sh BUILT ROOT pill NAME  one pill (the Arch package ostrobar-NAME)
#
# Run it in the repository. BUILT is cargo's release folder, where pills.json and crates.txt must also be. They are made by
# `packaging/pills.py catalogue` and packaging/licences.py. ROOT is where to install, such as /usr in a package.
set -euo pipefail
built=$1 root=$2
shift 2
lib=$root/lib/ostrobar share=$root/share/ostrobar

install_program() { install -Dm755 -t "$lib" "$built/$1"; }

install_pill() {
    local to=$share/pills/$1 file
    install_program "ostrobar-$1"
    for file in "pills/$1/"*Config.json "pills/$1/README.md" "pills/$1/install.sh"; do
        [ ! -f "$file" ] || install -Dm644 -t "$to" "$file"
    done
    install -Dm644 -t "$to/languages" "pills/$1/languages/"*.json
}

install_bar() {
    install_program ostrobar
    install_program ostrobar-theming
    install_program ostrobar-prompter
    install_program ostrobar-restarter
    install_program ostrobar-setup
    install_pill settings
    install -d "$root/bin" "$share/docs"
    ln -sfn ../lib/ostrobar/ostrobar "$root/bin/ostrobar"
    install -Dm644 packaging/ostrobar.bash "$root/share/bash-completion/completions/ostrobar"
    install -Dm644 -t "$share" config.default.json CHANGELOG.md "$built/pills.json"
    cp -r --no-preserve=ownership themes languages keys theming capture python "$share"
    cp -r --no-preserve=ownership docs/reference docs/how-to "$share/docs"
    install -Dm644 -t "$root/share/licenses/ostrobar" LICENSE THIRD-PARTY.md "$built/crates.txt" LICENSES/*
}

case ${1:-} in
    "") install_bar
        for name in $(python3 packaging/pills.py list); do
            [ "$name" = settings ] || install_pill "$name"
        done ;;
    bar) install_bar ;;
    pill) install_pill "$2"
        install -Dm644 -t "$root/share/licenses/ostrobar-$2" LICENSE ;;
    *) sed -n '2,10p' "$0" >&2; exit 2 ;;
esac
