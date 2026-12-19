#!/bin/sh
# The capture plugin (ostrobar-capture): what the bar leaves out of screen captures (config "captures") is left out of them,
# where Hyprland alone paints it black.
#
#   plugin.sh build    fetches it (git) and builds it for the Hyprland that's installed
#   plugin.sh ensure   loaded, and first built again if it isn't built for the Hyprland that runs. Does nothing while it was never
#                      fetched, or hyprland.lua doesn't load it. The bar runs this at its start
#
# It's in ~/.local/share/ostrobar/capture. Needs git, make, a C++ compiler, pkg-config and Hyprland's headers.
# OSTROBAR_CAPTURE_REPO: another place to fetch it from.
dir=${XDG_DATA_HOME:-$HOME/.local/share}/ostrobar/capture
so=$dir/ostrobar-capture.so
repo=${OSTROBAR_CAPTURE_REPO:-https://github.com/ostropunk/ostrobar-capture}

# (its version and commit; without a Hyprland that runs: the installed one's)
hyprland() { { hyprctl version -j 2>/dev/null || Hyprland --version-json; } | grep -E '"(commit|tag)"'; }
loaded() { hyprctl plugin list 2>/dev/null | grep -q ostrobar-capture; }
wanted() { grep -Eqs '^([^-]|-[^-])*ostrobar-capture\.so' "${XDG_CONFIG_HOME:-$HOME/.config}/hypr/hyprland.lua"; }
fresh() { [ "$(cat "$dir/.built-for" 2>/dev/null)" = "$(hyprland)" ]; }

build() {
    if [ -d "$dir/.git" ]; then
        git -C "$dir" fetch -q --depth 1 origin HEAD && git -C "$dir" reset -q --hard FETCH_HEAD || return 1
    else
        mkdir -p "${dir%/*}" && git clone -q --depth 1 "$repo" "$dir" || return 1
    fi
    # (from scratch: make doesn't know that Hyprland's headers are others)
    rm -f "$so"
    make -s -C "$dir" >"$dir/build.log" 2>&1 || { tail -5 "$dir/build.log" >&2; return 1; }
    hyprland >"$dir/.built-for"
}

case ${1:-} in
    build) build ;;
    ensure)
        [ -d "$dir/.git" ] && wanted || exit 0
        loaded && exit 0
        new=
        [ -f "$so" ] && fresh || { build && new=yes; } || exit 1
        # the same Hyprland can refuse it too, when its package was built again
        case $(hyprctl plugin load "$so" 2>&1) in
            *"version mismatch"*)
                [ -z "$new" ] || { echo "built for the Hyprland that's installed: log in again" >&2; exit 1; }
                build && hyprctl plugin load "$so" >/dev/null ;;
        esac ;;
    *) sed -n '2,/^[^#]/s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
