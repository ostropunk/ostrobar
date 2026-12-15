#!/bin/sh
# The capture plugin (ostrobar-capture): layers the bar leaves out of screen captures
# (config "captures") are left out of them, instead of painted black by Hyprland.
#
#   capture-plugin.sh build     fetch it (git) and build it against the running Hyprland's headers
#   capture-plugin.sh ensure    built for the running Hyprland (else built again, also when Hyprland
#                               refuses it as built against other headers), and loaded; does
#                               nothing while it isn't installed or hyprland.lua doesn't load it
#                               (./install.sh --undo took the line out): the bar runs this at its start
#   capture-plugin.sh status    missing | stale (built for another Hyprland) | built | loaded
#
# It lives in ~/.local/share/ostrobar/capture; the installer builds it and adds the load
# line to hyprland.lua. Needs git, make, a C++ compiler, pkg-config and Hyprland's headers.
# OSTROBAR_CAPTURE_REPO / OSTROBAR_CAPTURE_REF: another place to fetch it from (tests, forks).
dir=${XDG_DATA_HOME:-$HOME/.local/share}/ostrobar/capture
# (its folder and repo had "hyprland" in their names before 2026-12-01: an install there moves here)
old=${XDG_DATA_HOME:-$HOME/.local/share}/ostrobar/hyprland-capture
if [ -d "$old" ] && [ ! -e "$dir" ]; then
    mv "$old" "$dir" && git -C "$dir" remote set-url origin https://github.com/ostropunk/ostrobar-capture 2>/dev/null
fi
so=$dir/ostrobar-capture.so
repo=${OSTROBAR_CAPTURE_REPO:-https://github.com/ostropunk/ostrobar-capture}
ref=${OSTROBAR_CAPTURE_REF:-main}

running() { hyprctl version -j 2>/dev/null | jq -r '.commit + " " + .tag'; }
loaded() { hyprctl plugin list -j 2>/dev/null | jq -e 'any(.[]; .name == "ostrobar-capture")' >/dev/null; }
# hyprland.lua loads it: a line with it, not commented out (--)
wanted() { grep -Eqs '^([^-]|-[^-])*ostrobar-capture\.so' "${XDG_CONFIG_HOME:-$HOME/.config}/hypr/hyprland.lua"; }
fresh() { [ -f "$so" ] && [ "$(cat "$dir/.built-for" 2>/dev/null)" = "$(running)" ]; }

build() {
    if [ -d "$dir/.git" ]; then          # (the branch it was fetched from, unless another is asked for)
        r=${OSTROBAR_CAPTURE_REF:-$(git -C "$dir" rev-parse --abbrev-ref HEAD 2>/dev/null || echo main)}
        git -C "$dir" fetch -q --depth 1 origin "$r" && git -C "$dir" reset -q --hard FETCH_HEAD || return 1
    else
        mkdir -p "${dir%/*}" && git clone -q --depth 1 -b "$ref" "$repo" "$dir" || return 1
    fi
    # always from scratch: make only knows main.cpp, not Hyprland's headers (which a Hyprland update changes)
    rm -f "$so"
    make -s -C "$dir" >"$dir/build.log" 2>&1 || { tail -5 "$dir/build.log" >&2; return 1; }
    running > "$dir/.built-for"
}

case $1 in
    build)  build ;;
    ensure) [ -f "$so" ] && wanted || exit 0
            fresh || build || exit 1
            loaded && exit 0
            # the same Hyprland version can still refuse it: a rebuilt package (or a new hyprutils)
            # changes what it was built against; the plugin then says "version mismatch": build again
            case $(hyprctl plugin load "$so" 2>&1) in
                *"version mismatch"*) build && hyprctl plugin load "$so" >/dev/null ;;
            esac ;;
    status) if loaded; then echo loaded; elif [ ! -f "$so" ]; then echo missing
            elif fresh; then echo built; else echo stale; fi ;;
    *)      awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$0"; exit 2 ;;
esac
