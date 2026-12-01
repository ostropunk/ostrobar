#!/usr/bin/env bash
# ostrobar's installer: the first thing to run, from the ostrobar folder, in a terminal:
#
#     ./install.sh              (or: bash install.sh)
#
# Or on its own, downloaded by itself: it fetches the rest first (git, then a clone into
# ~/.config/quickshell/ostrobar) and the installer there carries on:
#     bash install.sh           (or: curl -fsSL https://ostropunk.github.io/ostrobar/install.sh | bash)
#
#     ./install.sh --dry-run    asks the same questions, changes nothing
#     ./install.sh --undo       takes back what a run changed in your files (lines it added to
#                               kitty.conf, hyprland.lua …, files it made)
#     ./install.sh --apps [APP …]  only the apps that follow the theme: the ones named (e.g.
#                               qutebrowser, after installing it), or a choice of them all
#     ./install.sh --capture    only the capture plugin: what the bar leaves out of screen
#                               captures isn't painted black (config "captures")
#     ./install.sh --slim       keep only the core and the pills your config uses (a new install fetched
#                               by this file is slim from the start); --full: every folder again
#     ./install.sh --docs       the docs too (--dev: the docs, tests and devtools; --no-docs, --no-dev)
#
# It checks what ostrobar needs before anything else can work, explains each piece, and offers to
# install what's missing (it asks first, every time). Then it hands over to commands/install.py, which
# chooses the pills, the theme and the language, writes your config (~/.config/ostrobar/config.json),
# installs the pills' packages and sets up the pills that need it.
#
#   1. the system: Arch Linux (or one built on it), and not run as root
#   2. the window manager ostrobar runs on (Hyprland; more may come: then you choose)
#   3. the base: Python, Quickshell, an AUR helper (yay or paru)
#   4. commands/install.py
#
# Its text is in the bar's language (languages/<code>.json, like elements/scripts/lang.py): your config's
# "language", else the system's (LANG), else English. Read here with bash alone: Python may not be
# installed yet.
set -u

src="${BASH_SOURCE[0]:-}"          # (none when piped in: curl … | bash; then it's on its own, below)
HERE=""
if [ -n "$src" ]; then [[ "$src" == */* ]] || src="./$src"; HERE="$(cd "${src%/*}" && pwd)"; fi
DRY=0

# ── on its own: this file downloaded alone (or piped: curl … | bash), not inside the ostrobar folder ──
# Then the rest of ostrobar comes first: git if it's missing (the system brought up to date with it, as
# Arch wants), the repository cloned into ~/.config/quickshell/ostrobar, and that folder's install.sh
# takes over with the same options. In English: the translations come with the rest.
# OSTROBAR_REPO / OSTROBAR_BRANCH: another source (a fork, a test bundle).
# The clone is slim: the core and the pills the config uses, each file fetched only when it's checked
# out (commands/install.py fetches the pills you choose; the bar adds and drops them later). --full
# clones everything; --docs / --dev add the docs / the developer's files.
# (keep this list as commands/install.py CORE_DIRS: tests/install_test.py checks it)
CORE_DIRS=(commands elements languages LICENSES pillset themes theming pills/configCheck pills/settings)
# (--help first, wherever it's run from: it only shows what this does, it never fetches or hands over)
for a in "$@"; do
    case "$a" in -h|--help)
        if [ -f "${BASH_SOURCE[0]:-}" ]; then sed -n '2,24p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        else echo "ostrobar's installer. Read it first: curl -fsSLO https://ostropunk.github.io/ostrobar/install.sh; less install.sh"; fi
        exit 0 ;;
    esac
done
if [ ! -f "$HERE/commands/install.py" ] || [ ! -f "$HERE/shell.qml" ]; then
    REPO="${OSTROBAR_REPO:-https://github.com/ostropunk/ostrobar.git}"
    TARGET="${XDG_CONFIG_HOME:-$HOME/.config}/quickshell/ostrobar"
    # (piped in, bash reads this script from stdin: the answers come from the terminal instead)
    tty_in=/dev/stdin; [ -t 0 ] || { [ -r /dev/tty ] && tty_in=/dev/tty; }
    yes_no() {   # yes_no "question": Enter = yes
        local a; printf '%s [Y/n] ' "$1"; read -r a <"$tty_in" || a=""
        case "${a,,}" in ""|y|yes|j|ja) return 0 ;; *) return 1 ;; esac
    }
    echo "ostrobar: a bar for your desktop."
    echo "This is its installer on its own; the rest of ostrobar comes from $REPO"
    echo "into $TARGET, then the installer there carries on."
    if [ "$(id -u)" = 0 ]; then echo "Run this as yourself, not as root (it asks for sudo when it needs to)."; exit 1; fi
    if [ -f "$TARGET/commands/install.py" ] && [ -f "$TARGET/install.sh" ]; then
        echo "ostrobar is already there: using it."
    elif [ -e "$TARGET" ] && [ -n "$(ls -A "$TARGET" 2>/dev/null)" ]; then
        echo "$TARGET is there already, and it isn't ostrobar: move it away and run this again."
        exit 1
    else
        if ! command -v git >/dev/null 2>&1; then
            echo
            echo "git is missing: it fetches ostrobar (and keeps it up to date later). Arch installs it with the"
            echo "system brought up to date (pacman asks for your password):"
            if command -v pacman >/dev/null 2>&1 && yes_no "  Install it now (sudo pacman -Syu --needed git)?"; then
                sudo pacman -Syu --needed git <"$tty_in" || { echo "That didn't work; the message above says why."; exit 1; }
            else
                echo "Install git (sudo pacman -Syu --needed git) and run this again."; exit 1
            fi
        fi
        echo
        mkdir -p "${TARGET%/*}"
        cloned=1 full=0 dirs=("${CORE_DIRS[@]}")
        for a in "$@"; do
            case "$a" in
                --full) full=1 ;;
                --docs) dirs+=(docs) ;;
                --dev)  dirs+=(docs tests devtools) ;;
            esac
        done
        # the pills your config names, when you have one already (a reinstall): there from the start
        conf="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"
        if [ -r "$conf" ]; then
            for n in $(grep -o '"[a-z][A-Za-z0-9]*"' "$conf" | tr -d '"' | sort -u); do dirs+=("pills/$n"); done
        fi
        if [ "$full" = 1 ]; then
            git clone ${OSTROBAR_BRANCH:+-b "$OSTROBAR_BRANCH"} "$REPO" "$TARGET" \
                || { echo "Couldn't fetch ostrobar from $REPO (the message above says why)."; exit 1; }
        else
            echo "A slim install: the core now, each pill when it's chosen (./install.sh --full: all of it)."
            git clone --filter=blob:none --sparse ${OSTROBAR_BRANCH:+-b "$OSTROBAR_BRANCH"} "$REPO" "$TARGET" \
                && git -C "$TARGET" sparse-checkout set --cone "${dirs[@]}" 2>/dev/null \
                || { echo "Couldn't fetch ostrobar from $REPO (the message above says why)."; exit 1; }
        fi
    fi
    # (a clone made just now: its own options are done with, the installer there carries on without them)
    if [ "${cloned:-0}" = 1 ]; then
        rest=()
        for a in "$@"; do case "$a" in --full|--docs|--dev) ;; *) rest+=("$a") ;; esac; done
        set -- "${rest[@]}"
    fi
    echo
    cd "$TARGET" || exit 1
    if [ "$tty_in" = /dev/tty ]; then exec ./install.sh "$@" </dev/tty; else exec ./install.sh "$@"; fi
fi
# only the apps that follow the theme (a browser installed later …), the capture plugin, which folders a
# slim install holds: no base check, straight to the helper
for a in "$@"; do
    case "$a" in --apps|--capture|--slim|--full|--docs|--dev|--no-docs|--no-dev)
        cd "$HERE" && exec python3 commands/install.py "$@" ;;
    esac
done

# ── the language: OSTROBAR_LANG, your config's "language", the system's, else English ──
lang="${OSTROBAR_LANG:-}"
conf="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"
if [ -z "$lang" ] && [ -r "$conf" ]; then
    lang="$(sed -n 's/^[[:space:]]*"language"[[:space:]]*:[[:space:]]*"\([A-Za-z_-]*\)".*/\1/p' "$conf" | head -1)"
fi
if [ -z "$lang" ]; then
    for v in "${LC_ALL:-}" "${LC_MESSAGES:-}" "${LANG:-}"; do
        [ -n "$v" ] || continue
        lang="${v%%[_.]*}"
        [ "$lang" = C ] || [ "$lang" = POSIX ] && lang=""
        break
    done
fi
declare -A STRINGS=()
# use_language code: its "strings" from now on (lines like   "English": "translation",   with \" and \\
# and \n unescaped); a code without a file → English
use_language() {
    lang="$1"
    [[ "$lang" =~ ^[A-Za-z][A-Za-z_-]*$ ]] && [ -f "$HERE/languages/$lang.json" ] || lang=en
    export OSTROBAR_LANG="$lang"        # commands/install.py goes on in it
    STRINGS=()
    local line k v
    while IFS= read -r line; do
        if [[ "$line" =~ ^[[:space:]]*\"((\\.|[^\"\\])*)\"[[:space:]]*:[[:space:]]*\"((\\.|[^\"\\])*)\" ]]; then
            k="${BASH_REMATCH[1]}" v="${BASH_REMATCH[3]}"
            k="${k//\\\"/\"}"; v="${v//\\\"/\"}"; v="${v//\\n/$'\n'}"; k="${k//\\n/$'\n'}"
            k="${k//\\\\/\\}"; v="${v//\\\\/\\}"
            [ -n "$v" ] && STRINGS["$k"]="$v"
        fi
    done < <([ "$lang" = en ] || cat "$HERE/languages/$lang.json")
    # the text console can't show every script (Japanese: no font there): English on it, the language
    # stays chosen for the bar (OSTROBAR_LANG). Said in English: it's for those who can't read the other.
    if [ "${TERM:-}" = linux ] && [ "$lang" != en ] && grep -q '"console"[[:space:]]*:[[:space:]]*false' "$HERE/languages/$lang.json"; then
        STRINGS=()
        echo "(The text console can't show $lang's characters: this goes on in English here; the bar will be in $lang.)"
    fi
}
use_language "$lang"
# T, then the English text and its args: the text in the language, %1, %2 … filled in from args
T() {
    local r="${STRINGS["$1"]:-$1}" i=1 a
    shift
    for a in "$@"; do r="${r//%$i/$a}"; i=$((i + 1)); done
    printf '%s' "$r"
}

for a in "$@"; do
    case "$a" in
        --dry-run) DRY=1 ;;
        --undo) cd "$HERE" && exec python3 commands/install.py --undo ;;
        -h|--help) sed -n '2,24p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "$(T "Unknown option: %1 (try --help)" "$a")"; exit 2 ;;
    esac
done

if [ -t 1 ]; then B=$'\e[1m'; D=$'\e[2m'; N=$'\e[0m'; else B=""; D=""; N=""; fi
heading() { printf '\n%s%s%s\n' "$B" "$1" "$N"; }
have() { command -v "$1" >/dev/null 2>&1; }

# ask "question" [default y|n] → 0 for yes. Enter takes the default; no more input (piped) too.
ask() {
    local hint def="${2:-y}" a
    local yes_hint no_hint
    hint="$(T "[Y/n]")"; yes_hint="${hint:1:1}"
    no_hint="$(T "[y/N]")"; no_hint="${no_hint:3:1}"
    [ "$def" = n ] && hint="$(T "[y/N]")"
    while true; do
        printf '%s %s ' "$1" "$hint"
        if ! read -r a; then echo; a=""; fi
        a="${a,,}"
        [ -z "$a" ] && a="$def"
        case "$a" in
            y|yes|j|ja) return 0 ;;
            n|no|nej) return 1 ;;
        esac
        # the letters the language's own hint shows: "[J/n]" → j and n
        [ "$a" = "${yes_hint,,}" ] && return 0
        [ "$a" = "${no_hint,,}" ] && return 1
    done
}

# run "command …": shows it, and runs it unless this is a dry run
run() {
    printf '  %s$ %s%s\n' "$D" "$*" "$N"
    [ "$DRY" = 1 ] && return 0
    "$@" || return
    [ "$1" = sudo ] && keep_sudo
    return 0
}
# once sudo has your password, it keeps it for the whole install (sudo forgets after a few quiet
# minutes, and a long download made it ask a second time): a refresh every minute, without asking,
# until this installer (and commands/install.py, which it becomes: the same process) ends
keep_sudo() {
    [ -n "${SUDO_KEEPER:-}" ] && return
    sudo -n true 2>/dev/null || return
    ( while kill -0 $$ 2>/dev/null; do sudo -n true 2>/dev/null; sleep 60; done ) &
    SUDO_KEEPER=$!
}

missing=()      # what's still missing at the end, for the summary

# ── first, the system's language (locale), so the rest can be read in it: none, C/POSIX, or one that
# isn't generated → offered one (Arch's locale-gen and systemd's localectl) ──
# A locale for each of the bar's languages (languages/*.json "locale") and en_US, the one that fits the
# keyboard layout first; it's enabled in /etc/locale.gen, generated, and set with localectl.
sys_lang="$(sed -n 's/^LANG=//p' /etc/locale.conf 2>/dev/null | tr -d '"' | head -1)"
locale_ok() { locale -a 2>/dev/null | grep -qix "${1%%.*}\.utf-\?8"; }
if have locale-gen && have localectl && { [ -z "$sys_lang" ] || [ "$sys_lang" = POSIX ] || [[ "$sys_lang" == C || "$sys_lang" == C.* ]] || ! locale_ok "$sys_lang"; }; then
    heading "$(T "The system's language")"
    if [[ "$sys_lang" == C || "$sys_lang" == C.* || "$sys_lang" == POSIX ]]; then
        T "The system's language (locale) is %1, the fallback with no language of its own: programs show English and dates and numbers in no country's way, and Quickshell warns about it." "$sys_lang"; echo
    elif [ -n "$sys_lang" ]; then
        T "The system's language (locale) is %1, which isn't set up for use: programs fall back to plain English without å, ä, ö and the like, and Quickshell warns about it." "$sys_lang"; echo
    else
        T "The system has no language (locale) set: programs fall back to plain English without å, ä, ö and the like, and Quickshell warns about it." ; echo
    fi
    # the keyboard: the desktop's layout (X11 Layout: se), else the console's keymap (sv-latin1, de, fr-latin9)
    layout="$(localectl status 2>/dev/null | sed -n 's/.*X11 Layout: *\([a-z]*\).*/\1/p' | head -1)"
    keymap="$(localectl status 2>/dev/null | sed -n 's/.*VC Keymap: *\([a-z]*\).*/\1/p' | head -1)"
    options=(en_US)
    for f in "$HERE"/languages/*.json; do
        l="$(sed -n 's/^[[:space:]]*"locale"[[:space:]]*:[[:space:]]*"\([A-Za-z_]*\)".*/\1/p' "$f" | head -1)"
        [ -n "$l" ] && [[ " ${options[*]} " != *" $l "* ]] && options+=("$l")
    done
    def=1 i=1
    for o in "${options[@]}"; do
        c="${o#*_}" l="${o%%_*}"
        { [ -n "$layout" ] && [ "${c,,}" = "$layout" ]; } || { [ -z "$layout" ] && [ -n "$keymap" ] && { [ "$keymap" = "$l" ] || [ "$keymap" = "${c,,}" ]; }; } && def=$i
        i=$((i + 1))
    done
    # the one the system names (just not generated yet) comes first: it's what was chosen
    want="${sys_lang%%.*}"
    if [[ "$want" =~ ^[a-z]{2,3}_[A-Z]{2}$ ]] && grep -q "^#\?[[:space:]]*$want\.UTF-8 UTF-8" /etc/locale.gen; then
        [[ " ${options[*]} " == *" $want "* ]] || options+=("$want")
        i=1; for o in "${options[@]}"; do [ "$o" = "$want" ] && def=$i; i=$((i + 1)); done
    fi
    i=1
    for o in "${options[@]}"; do
        printf '  %d %s %s.UTF-8\n' "$i" "$([ "$i" = "$def" ] && echo "→" || echo " ")" "$o"
        i=$((i + 1))
    done
    chosen=""
    while true; do
        printf '%s ' "$(T "A number, another one (like de_DE), or n to leave it; Enter = %1:" "$def")"
        read -r a || a=n
        [ -z "$a" ] && a="$def"
        case "$a" in n|N) break ;; esac
        if [[ "$a" =~ ^[0-9]+$ ]] && [ "$a" -ge 1 ] && [ "$a" -le "${#options[@]}" ]; then chosen="${options[$((a - 1))]}"; break; fi
        if [[ "$a" =~ ^[a-z]{2,3}_[A-Z]{2}$ ]] && grep -q "^#\?[[:space:]]*$a\.UTF-8 UTF-8" /etc/locale.gen; then chosen="$a"; break; fi
        T "(%1: not in the list, nor in /etc/locale.gen)" "$a"; echo
    done
    if [ -n "$chosen" ]; then
        loc="$chosen.UTF-8"
        if run sudo sed -i "s/^#[[:space:]]*\($loc UTF-8\)/\1/" /etc/locale.gen && run sudo locale-gen \
                && run sudo localectl set-locale "LANG=$loc"; then
            export LANG="$loc"
            # the installer in it too, unless your config names a language of its own
            { [ -r "$conf" ] && grep -q '"language"' "$conf"; } || use_language "${chosen%%_*}"
            T "Set. Programs started from now on use it; all of them once you log in again."; echo
        else
            T "That didn't work; the message above says why."; echo
        fi
    else
        T "Left as it is."; echo
    fi
fi

printf '%s\n' "$(T "%1: a bar for your desktop." "${B}ostrobar${N}")$([ "$DRY" = 1 ] && printf '  %s%s%s' "$D" "$(T "(dry run: nothing is changed)")" "$N")"
T "This checks what ostrobar needs and helps you install it. Nothing changes before you say yes."; echo

# ───────────────────────── 1. the system ─────────────────────────
heading "$(T "The system")"
if [ "$(id -u)" = 0 ]; then
    T "Run this as yourself, not as root (or with sudo): ostrobar goes in your own home folder."; echo
    T "It asks for your password itself when it installs something."; echo
    exit 1
fi
os_id="" os_like="" os_name="$(T "this system")"
if [ -r /etc/os-release ]; then
    os_id="$(. /etc/os-release; echo "${ID:-}")"
    os_like="$(. /etc/os-release; echo "${ID_LIKE:-}")"
    os_name="$(. /etc/os-release; echo "${PRETTY_NAME:-${NAME:-}}")"
    [ -n "$os_name" ] || os_name="$(T "this system")"
fi
if ! have pacman || { [ "$os_id" != arch ] && [[ " $os_like " != *" arch "* ]]; }; then
    T "ostrobar is made for Arch Linux (and systems built on it, like EndeavourOS or CachyOS), which"; echo
    if have pacman; then
        T "install software with pacman. This is %1, so this installer can't install things for you." "$os_name"; echo
    else
        T "install software with pacman. pacman isn't found here (%1), so this installer can't" "$os_name"; echo
        T "install things for you."; echo
    fi
    echo
    T "What ostrobar needs, to find in your system's own package manager:"; echo
    T "  - Hyprland (the window manager), Quickshell (draws the bar), Python 3"; echo
    T "  - and each pill's own packages: pills/<name>/<Name>Config.json, \"dependencies\""; echo
    T "(the names there are Arch's; yours may differ). Then: python3 commands/install.py"; echo
    exit 1
fi
T "%1, with pacman: good." "$os_name"; echo

# ───────────────────────── 2. the window manager ─────────────────────────
# One line per window manager ostrobar supports: key|name|program|package|what to know.
# A second line makes this a choice; the key goes to commands/install.py as OSTROBAR_WM.
WMS=(
    "hyprland|Hyprland|Hyprland|hyprland|$(T "a tiling window manager for Wayland. You log in to it from your login screen (or type start-hyprland on a text console). Its settings are ~/.config/hypr/hyprland.lua.")"
)
heading "$(T "The window manager")"
T "The window manager arranges your windows and draws the desktop; ostrobar is a bar for it."; echo
if [ "${#WMS[@]}" = 1 ]; then
    wm="${WMS[0]}"
    IFS='|' read -r _ name _ _ _ <<<"$wm"
    T "ostrobar runs on %1 (the only one so far)." "$name"; echo
else
    i=1
    for w in "${WMS[@]}"; do
        IFS='|' read -r _ name prog _ _ <<<"$w"
        printf '  %d  %s%s\n' "$i" "$name" "$(have "$prog" && echo "  $(T "(installed)")")"
        i=$((i + 1))
    done
    while true; do
        printf '%s ' "$(T "Which one (a number):")"
        read -r n || exit 1
        if [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le "${#WMS[@]}" ]; then
            wm="${WMS[$((n - 1))]}"; break
        fi
    done
fi
IFS='|' read -r WM WM_NAME WM_PROG WM_PKG WM_ABOUT <<<"$wm"

# ───────────────────────── 3. the base ─────────────────────────
heading "$(T "The base")"
T "Four things everything else stands on. What's there already is just ticked off."; echo

# Arch's package lists: installing works only from up-to-date ones (a fresh install's are as old as the
# medium it came from, and the mirrors drop old package files: everything in one go then fails). Arch has
# no partial updates (pacman -Sy alone breaks things), so the whole system is updated first.
if [ -d /var/lib/pacman/sync ] && ! find /var/lib/pacman/sync -maxdepth 1 -name '*.db' -mmin -1440 2>/dev/null | grep -q .; then
    echo
    printf '  ! %s\n' "$(T "Arch's package lists here are more than a day old. Arch installs only from up-to-date ones: the mirrors drop old package files, and installing then fails.")" \
        | fold -s -w 96 | sed '2,$s/^/    /'
    if ask "    $(T "Update the system now (sudo pacman -Syu)?")"; then
        run sudo pacman -Syu || echo "    $(T "That didn't work; the message above says why.")"
    else
        echo "    $(T "Later, by hand:  %1" "sudo pacman -Syu")"
    fi
fi

# pkg_step "Name" program package "what it is"
pkg_step() {
    local name="$1" prog="$2" pkg="$3" about="$4"
    if have "$prog"; then
        printf '\n  ✓ %s%s%s  %s%s%s\n' "$B" "$name" "$N" "$D" "$(T "(installed)")" "$N"
        return 0
    fi
    echo
    printf '  ✗ %s\n' "$(T "%1 is missing: %2" "$B$name$N" "$about")" | fold -s -w 96 | sed '2,$s/^/    /'
    echo "    $(T "It's in Arch's own repositories, installed with pacman (it asks for your password):")"
    if ask "    $(T "Install it now?")"; then
        run sudo pacman -S --needed "$pkg" && { [ "$DRY" = 1 ] || have "$prog"; } && return 0
        echo "    $(T "That didn't work; the message above says why.")"
    else
        echo "    $(T "Later, by hand:  %1" "sudo pacman -S $pkg")"
    fi
    missing+=("$name ($pkg)")
    return 1
}

pkg_step "Python" python3 python \
    "$(T "the programming language the rest of this installer and several pills are written in.")"
pkg_step "$WM_NAME" "$WM_PROG" "$WM_PKG" "$WM_ABOUT"
# version_step "Name" "installed version" "minimum" "why that one": too old → offers the system update
# (Arch has no partial updates: one program is updated with everything else)
version_step() {
    local name="$1" have_v="$2" min="$3" why="$4"
    [ -n "$have_v" ] || return 0
    [ "$(printf '%s\n' "$min" "$have_v" | sort -V | head -1)" = "$min" ] && return 0
    echo
    printf '  ✗ %s\n' "$(T "%1 is too old: ostrobar needs %2 or later (%3)." "$B$name $have_v$N" "$min" "$why")" \
        | fold -s -w 96 | sed '2,$s/^/    /'
    echo "    $(T "Arch updates it with the whole system:")"
    if ask "    $(T "Update the system now (sudo pacman -Syu)?")"; then
        run sudo pacman -Syu || echo "    $(T "That didn't work; the message above says why.")"
        echo "    $(T "Log out and in again afterwards, so the new version runs.")"
    else
        echo "    $(T "Later, by hand:  %1" "sudo pacman -Syu")"
        missing+=("$(T "%1 %2 or later (you have %3)" "$name" "$min" "$have_v")")
    fi
}

# Hyprland 0.57 or later: the first that reads only hyprland.lua (hyprland.conf is gone), and the bar
# talks to it in Lua (hl.dsp…).
if [ "$WM" = hyprland ] && have Hyprland; then
    version_step "Hyprland" "$(Hyprland --version 2>/dev/null | sed -n 's/^Hyprland \([0-9][0-9.]*\).*/\1/p' | head -1)" \
        0.57 "$(T "the version with the Lua config, hyprland.lua, that the bar works with")"
fi
pkg_step "Quickshell" qs quickshell \
    "$(T "the program that draws the bar. ostrobar is a set of files Quickshell reads (its 'configuration').")"
# Quickshell 0.3.2: the version ostrobar is made and tested with. A newer release line (0.4 …) is
# only named, not refused: it most likely works.
QS_TESTED=0.3.2
if have qs; then
    qv="$(qs --version 2>/dev/null | sed -n 's/^Quickshell \([0-9][0-9.]*\).*/\1/p' | head -1)"
    version_step "Quickshell" "$qv" "$QS_TESTED" "$(T "the version it's made and tested with")"
    if [ -n "$qv" ] && [ "${qv%.*}" != "${QS_TESTED%.*}" ] && [ "$(printf '%s\n' "$QS_TESTED" "$qv" | sort -V | head -1)" = "$QS_TESTED" ]; then
        printf '    %s%s\n' "$D" "$(T "Quickshell %1 is newer than ostrobar has been tested with (%2): it most likely works;" "$qv" "$QS_TESTED")"
        printf '    %s%s\n' "$(T "if something looks wrong, %1 shows why (and a bug report helps)." "qs log -p $HERE")" "$N"
    fi
fi

# The AUR helper: not in Arch's repositories, so it's built from the AUR once by hand.
aur_helper=""
for h in yay paru; do have "$h" && { aur_helper="$h"; break; }; done
if [ -n "$aur_helper" ]; then
    printf '\n  ✓ %s%s%s  %s(%s)%s\n' "$B" "$(T "An AUR helper")" "$N" "$D" "$aur_helper" "$N"
else
    printf '\n  ✗ %s\n' "$(T "%1 is missing. The AUR (Arch User Repository) holds software that" "$B$(T "An AUR helper")$N")"
    echo "    $(T "Arch's own repositories don't: build recipes written by other users. Some pills need a")"
    echo "    $(T "package from there, and an AUR helper (yay or paru) fetches, builds and installs them like")"
    echo "    $(T "pacman does. AUR packages aren't checked by Arch: install only what you trust.")"
    echo "    $(T "yay is built once from the AUR itself; that needs git and base-devel (the build tools):")"
    if ask "    $(T "Install yay now?")"; then
        tmp="$(mktemp -d)"
        if run sudo pacman -S --needed git base-devel \
            && run git clone --depth 1 https://aur.archlinux.org/yay-bin.git "$tmp/yay-bin" \
            && { printf '  %s$ cd %s && makepkg -si%s\n' "$D" "$tmp/yay-bin" "$N"; [ "$DRY" = 1 ] || (cd "$tmp/yay-bin" && makepkg -si); } \
            && { [ "$DRY" = 1 ] || have yay; }; then
            aur_helper=yay
            rm -rf "$tmp"
        else
            rm -rf "$tmp"
            echo "    $(T "That didn't work; the message above says why.")"
            missing+=("$(T "an AUR helper (yay or paru)")")
        fi
    else
        echo "    $(T "Later, by hand:")"
        echo "      sudo pacman -S --needed git base-devel"
        echo "      git clone https://aur.archlinux.org/yay-bin.git && cd yay-bin && makepkg -si"
        echo "    $(T "Without one, pills that need an AUR package get their names listed to install yourself.")"
        missing+=("$(T "an AUR helper (yay or paru)")")
    fi
fi

# ───────────────────────── 4. on to the rest ─────────────────────────
heading "$(T "Then the bar itself")"
if [ "${#missing[@]}" -gt 0 ]; then
    T "Still missing:"; echo
    printf '  - %s\n' "${missing[@]}"
fi
if ! have python3 && [ "$DRY" = 0 ]; then
    T "Without Python the rest can't run. Install it (sudo pacman -S python) and run ./install.sh again."; echo
    exit 1
fi
if [ "$WM" = hyprland ] && [ -z "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
    T "(You're not in Hyprland right now: that's fine for installing. The bar starts once you log in to it.)"; echo
fi
T "Now the pills, the theme and the language: commands/install.py takes over."; echo
if ! ask "$(T "Go on?")"; then
    T "Later:  ./install.sh again"; echo
    exit 0
fi
cd "$HERE" || exit 1
args=()
[ "$DRY" = 1 ] && args+=(--dry-run)
if [ "$DRY" = 1 ] && ! have python3; then
    echo "  \$ python3 commands/install.py --dry-run   ($(T "dry run: Python isn't there to run it"))"
    exit 0
fi
OSTROBAR_WM="$WM" exec python3 commands/install.py "${args[@]}"
