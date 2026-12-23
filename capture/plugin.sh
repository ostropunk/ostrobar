#!/bin/sh
# Handles the bar's two plugins for Hyprland. Both work without the bar as well.
#
#   capture   ostrobar-capture. "captures" in the config says what should be left out of screenshots and recordings. Hyprland alone
#             paints those things black. With the plugin, they aren't there at all
#   lens      ostrobar-cursor-lens, a magnifying glass that follows the cursor
#
#   plugin.sh build <plugin>    fetches it with git and builds it for the installed Hyprland
#   plugin.sh ensure [plugin]   loads it, or both, and first builds it again if it was built for another version of Hyprland. Does
#                               nothing if it was never fetched, or if hyprland.lua doesn't load it. The bar runs this when it starts
#
# The plugins are in ~/.local/share/ostrobar. To build them, you need git, make, a C++ compiler, pkg-config and Hyprland's headers.
# Set OSTROBAR_CAPTURE_REPO or OSTROBAR_LENS_REPO to fetch one from somewhere else.
if [ "$*" = ensure ]; then
    sh "$0" ensure capture; first=$?
    sh "$0" ensure lens && exit $first
    exit 1
fi
case ${2:-} in
    capture) name=ostrobar-capture; repo=$OSTROBAR_CAPTURE_REPO ;;
    lens) name=ostrobar-cursor-lens; repo=$OSTROBAR_LENS_REPO ;;
    *) set -- ;;
esac
dir=${XDG_DATA_HOME:-$HOME/.local/share}/ostrobar/${2:-}
so=$dir/$name.so
repo=${repo:-https://github.com/ostropunk/$name}

# Prints Hyprland's version and commit: those of the running one, or else of the installed one.
hyprland() { { hyprctl version -j 2>/dev/null || Hyprland --version-json; } | grep -E '"(commit|tag)"'; }
loaded() { hyprctl plugin list 2>/dev/null | grep -q "$name"; }
wanted() { grep -Eqs "^([^-]|-[^-])*$name\.so" "${XDG_CONFIG_HOME:-$HOME/.config}/hypr/hyprland.lua"; }
fresh() { [ "$(cat "$dir/.built-for" 2>/dev/null)" = "$(hyprland)" ]; }

build() {
    if [ -d "$dir/.git" ]; then
        git -C "$dir" fetch -q --depth 1 origin HEAD && git -C "$dir" reset -q --hard FETCH_HEAD || return 1
    else
        mkdir -p "${dir%/*}" && git clone -q --depth 1 "$repo" "$dir" || return 1
    fi
    # Build everything again, because make doesn't notice that Hyprland's headers have changed.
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
        # Hyprland can refuse the plugin even if the version is the same, if its package has been built again.
        case $(hyprctl plugin load "$so" 2>&1) in
            *"version mismatch"*)
                [ -z "$new" ] || { echo "built for the Hyprland that's installed: log in again" >&2; exit 1; }
                build && hyprctl plugin load "$so" >/dev/null ;;
        esac ;;
    *) sed -n '2,/^[^#]/s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
