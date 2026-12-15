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

# (the comment above is what --help shows.) Its text is in the bar's language (languages/<code>.json, like elements/scripts/language.py): your config's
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
        if [ -f "${BASH_SOURCE[0]:-}" ]; then awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"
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
declare -A WORDS=() EN=()
# read_words FILE ARRAY: the bar's words in a language file, by key (lines like   "key": "text",   with
# \" and \\ and \n unescaped), its "from" block left out (devtools/language-check.py's marks, no text)
read_words() {
    local -n into="$2"
    local line k v from=0
    while IFS= read -r line; do
        if [[ "$line" =~ ^[[:space:]]*\"from\"[[:space:]]*:[[:space:]]*\{ ]]; then from=1; continue; fi
        if [ "$from" = 1 ]; then [[ "$line" =~ ^[[:space:]]*\} ]] && from=0; continue; fi
        if [[ "$line" =~ ^[[:space:]]*\"((\\.|[^\"\\])*)\"[[:space:]]*:[[:space:]]*\"((\\.|[^\"\\])*)\" ]]; then
            k="${BASH_REMATCH[1]}" v="${BASH_REMATCH[3]}"
            v="${v//\\\"/\"}"; v="${v//\\n/$'\n'}"; v="${v//\\\\/\\}"
            [ -n "$v" ] && into["$k"]="$v"
        fi
    done < "$1"
}
read_words "$HERE/languages/en.json" EN        # where every word starts (a word the language lacks)
# use_language code: its words from now on; a code without a file → English
use_language() {
    lang="$1"
    [[ "$lang" =~ ^[A-Za-z][A-Za-z_-]*$ ]] && [ -f "$HERE/languages/$lang.json" ] || lang=en
    export OSTROBAR_LANG="$lang"        # commands/install.py goes on in it
    WORDS=()
    [ "$lang" = en ] || read_words "$HERE/languages/$lang.json" WORDS
    # the text console can't show every script (Japanese: no font there): English on it, the language
    # stays chosen for the bar (OSTROBAR_LANG). Said in English: it's for those who can't read the other.
    if [ "${TERM:-}" = linux ] && [ "$lang" != en ] && grep -q '"console"[[:space:]]*:[[:space:]]*false' "$HERE/languages/$lang.json"; then
        WORDS=()
        echo "(The text console can't show $lang's characters: this goes on in English here; the bar will be in $lang.)"
    fi
}
use_language "$lang"
# T bar.key name=value …: the words in the language (else English, else the key), {name} filled in
# (as Language.t and language.py's tr: languages/README.md)
T() {
    local k="${1#bar.}" r a n
    r="${WORDS["$k"]:-${EN["$k"]:-$1}}"
    shift
    for a in "$@"; do n="${a%%=*}"; r="${r//"{$n}"/"${a#*=}"}"; done
    printf '%s' "$r"
}

for a in "$@"; do
    case "$a" in
        --dry-run) DRY=1 ;;
        --undo) cd "$HERE" && exec python3 commands/install.py --undo ;;
        -h|--help) awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"; exit 0 ;;
        *) echo "$(T "bar.unknown_option_try_help" option="$a")"; exit 2 ;;
    esac
done

if [ -t 1 ]; then B=$'\e[1m'; D=$'\e[2m'; N=$'\e[0m'; else B=""; D=""; N=""; fi
heading() { printf '\n%s%s%s\n' "$B" "$1" "$N"; }
have() { command -v "$1" >/dev/null 2>&1; }

# ask "question" [default y|n] → 0 for yes. Enter takes the default; no more input (piped) too.
ask() {
    local hint def="${2:-y}" a
    local yes_hint no_hint
    hint="$(T "bar.hint_yes")"; yes_hint="${hint:1:1}"
    no_hint="$(T "bar.hint_no")"; no_hint="${no_hint:3:1}"
    [ "$def" = n ] && hint="$(T "bar.hint_no")"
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
    heading "$(T "bar.the_system_s_language")"
    if [[ "$sys_lang" == C || "$sys_lang" == C.* || "$sys_lang" == POSIX ]]; then
        T "bar.the_system_s_language_locale_is" sys_lang="$sys_lang"; echo
    elif [ -n "$sys_lang" ]; then
        T "bar.the_system_s_language_locale_is_2" sys_lang="$sys_lang"; echo
    else
        T "bar.the_system_has_no_language_locale" ; echo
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
        printf '%s ' "$(T "bar.a_number_another_one_like_de" default="$def")"
        read -r a || a=n
        [ -z "$a" ] && a="$def"
        case "$a" in n|N) break ;; esac
        if [[ "$a" =~ ^[0-9]+$ ]] && [ "$a" -ge 1 ] && [ "$a" -le "${#options[@]}" ]; then chosen="${options[$((a - 1))]}"; break; fi
        if [[ "$a" =~ ^[a-z]{2,3}_[A-Z]{2}$ ]] && grep -q "^#\?[[:space:]]*$a\.UTF-8 UTF-8" /etc/locale.gen; then chosen="$a"; break; fi
        T "bar.not_in_the_list_nor_in" locale="$a"; echo
    done
    if [ -n "$chosen" ]; then
        loc="$chosen.UTF-8"
        if run sudo sed -i "s/^#[[:space:]]*\($loc UTF-8\)/\1/" /etc/locale.gen && run sudo locale-gen \
                && run sudo localectl set-locale "LANG=$loc"; then
            export LANG="$loc"
            # the installer in it too, unless your config names a language of its own
            { [ -r "$conf" ] && grep -q '"language"' "$conf"; } || use_language "${chosen%%_*}"
            T "bar.set_programs_started_from_now_on"; echo
        else
            T "bar.that_didn_t_work_the_message"; echo
        fi
    else
        T "bar.left_as_it_is_2"; echo
    fi
fi

printf '%s\n' "$(T "bar.a_bar_for_your_desktop" name="${B}ostrobar${N}")$([ "$DRY" = 1 ] && printf '  %s%s%s' "$D" "$(T "bar.dry_run_nothing_is_changed_2")" "$N")"
T "bar.this_checks_what_ostrobar_needs_and"; echo

# ───────────────────────── 1. the system ─────────────────────────
heading "$(T "bar.the_system")"
if [ "$(id -u)" = 0 ]; then
    T "bar.run_this_as_yourself_not_as"; echo
    T "bar.it_asks_for_your_password_itself"; echo
    exit 1
fi
os_id="" os_like="" os_name="$(T "bar.this_system")"
if [ -r /etc/os-release ]; then
    os_id="$(. /etc/os-release; echo "${ID:-}")"
    os_like="$(. /etc/os-release; echo "${ID_LIKE:-}")"
    os_name="$(. /etc/os-release; echo "${PRETTY_NAME:-${NAME:-}}")"
    [ -n "$os_name" ] || os_name="$(T "bar.this_system")"
fi
if ! have pacman || { [ "$os_id" != arch ] && [[ " $os_like " != *" arch "* ]]; }; then
    T "bar.ostrobar_is_made_for_arch_linux"; echo
    if have pacman; then
        T "bar.install_software_with_pacman_this_is" os_name="$os_name"; echo
    else
        T "bar.install_software_with_pacman_pacman_isn" os_name="$os_name"; echo
        T "bar.install_things_for_you"; echo
    fi
    echo
    T "bar.what_ostrobar_needs_to_find_in"; echo
    T "bar.hyprland_the_window_manager_quickshell_draws"; echo
    T "bar.and_each_pill_s_own_packages"; echo
    T "bar.the_names_there_are_arch_s"; echo
    exit 1
fi
T "bar.with_pacman_good" os_name="$os_name"; echo

# ───────────────────────── 2. the window manager ─────────────────────────
# One line per window manager ostrobar supports: key|name|program|package|what to know.
# A second line makes this a choice; the key goes to commands/install.py as OSTROBAR_WM.
WMS=(
    "hyprland|Hyprland|Hyprland|hyprland|$(T "bar.a_tiling_window_manager_for_wayland")"
)
heading "$(T "bar.the_window_manager")"
T "bar.the_window_manager_arranges_your_windows"; echo
if [ "${#WMS[@]}" = 1 ]; then
    wm="${WMS[0]}"
    IFS='|' read -r _ name _ _ _ <<<"$wm"
    T "bar.ostrobar_runs_on_the_only_one" name="$name"; echo
else
    i=1
    for w in "${WMS[@]}"; do
        IFS='|' read -r _ name prog _ _ <<<"$w"
        printf '  %d  %s%s\n' "$i" "$name" "$(have "$prog" && echo "  $(T "bar.installed")")"
        i=$((i + 1))
    done
    while true; do
        printf '%s ' "$(T "bar.which_one_a_number")"
        read -r n || exit 1
        if [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le "${#WMS[@]}" ]; then
            wm="${WMS[$((n - 1))]}"; break
        fi
    done
fi
IFS='|' read -r WM WM_NAME WM_PROG WM_PKG WM_ABOUT <<<"$wm"

# ───────────────────────── 3. the base ─────────────────────────
heading "$(T "bar.the_base")"
T "bar.four_things_everything_else_stands_on"; echo

# Arch's package lists: installing works only from up-to-date ones (a fresh install's are as old as the
# medium it came from, and the mirrors drop old package files: everything in one go then fails). Arch has
# no partial updates (pacman -Sy alone breaks things), so the whole system is updated first.
if [ -d /var/lib/pacman/sync ] && ! find /var/lib/pacman/sync -maxdepth 1 -name '*.db' -mmin -1440 2>/dev/null | grep -q .; then
    echo
    printf '  ! %s\n' "$(T "bar.arch_s_package_lists_here_are")" \
        | fold -s -w 96 | sed '2,$s/^/    /'
    if ask "    $(T "bar.update_the_system_now_sudo_pacman")"; then
        run sudo pacman -Syu || echo "    $(T "bar.that_didn_t_work_the_message")"
    else
        echo "    $(T "bar.later_by_hand_2" command="sudo pacman -Syu")"
    fi
fi

# pkg_step "Name" program package "what it is"
pkg_step() {
    local name="$1" prog="$2" pkg="$3" about="$4"
    if have "$prog"; then
        printf '\n  ✓ %s%s%s  %s%s%s\n' "$B" "$name" "$N" "$D" "$(T "bar.installed")" "$N"
        return 0
    fi
    echo
    printf '  ✗ %s\n' "$(T "bar.is_missing" package="$B$name$N" about="$about")" | fold -s -w 96 | sed '2,$s/^/    /'
    echo "    $(T "bar.it_s_in_arch_s_own")"
    if ask "    $(T "bar.install_it_now")"; then
        run sudo pacman -S --needed "$pkg" && { [ "$DRY" = 1 ] || have "$prog"; } && return 0
        echo "    $(T "bar.that_didn_t_work_the_message")"
    else
        echo "    $(T "bar.later_by_hand_2" command="sudo pacman -S $pkg")"
    fi
    missing+=("$name ($pkg)")
    return 1
}

pkg_step "Python" python3 python \
    "$(T "bar.the_programming_language_the_rest_of")"
pkg_step "$WM_NAME" "$WM_PROG" "$WM_PKG" "$WM_ABOUT"
# version_step "Name" "installed version" "minimum" "why that one": too old → offers the system update
# (Arch has no partial updates: one program is updated with everything else)
version_step() {
    local name="$1" have_v="$2" min="$3" why="$4"
    [ -n "$have_v" ] || return 0
    [ "$(printf '%s\n' "$min" "$have_v" | sort -V | head -1)" = "$min" ] && return 0
    echo
    printf '  ✗ %s\n' "$(T "bar.is_too_old_ostrobar_needs_or" have="$B$name $have_v$N" min="$min" why="$why")" \
        | fold -s -w 96 | sed '2,$s/^/    /'
    echo "    $(T "bar.arch_updates_it_with_the_whole")"
    if ask "    $(T "bar.update_the_system_now_sudo_pacman")"; then
        run sudo pacman -Syu || echo "    $(T "bar.that_didn_t_work_the_message")"
        echo "    $(T "bar.log_out_and_in_again_afterwards")"
    else
        echo "    $(T "bar.later_by_hand_2" command="sudo pacman -Syu")"
        missing+=("$(T "bar.or_later_you_have" name="$name" min="$min" have="$have_v")")
    fi
}

# Hyprland 0.57 or later: the first that reads only hyprland.lua (hyprland.conf is gone), and the bar
# talks to it in Lua (hl.dsp…).
if [ "$WM" = hyprland ] && have Hyprland; then
    version_step "Hyprland" "$(Hyprland --version 2>/dev/null | sed -n 's/^Hyprland \([0-9][0-9.]*\).*/\1/p' | head -1)" \
        0.57 "$(T "bar.the_version_with_the_lua_config")"
fi
pkg_step "Quickshell" qs quickshell \
    "$(T "bar.the_program_that_draws_the_bar")"
# Quickshell 0.3.2: the version ostrobar is made and tested with. A newer release line (0.4 …) is
# only named, not refused: it most likely works.
QS_TESTED=0.3.2
if have qs; then
    qv="$(qs --version 2>/dev/null | sed -n 's/^Quickshell \([0-9][0-9.]*\).*/\1/p' | head -1)"
    version_step "Quickshell" "$qv" "$QS_TESTED" "$(T "bar.the_version_it_s_made_and")"
    if [ -n "$qv" ] && [ "${qv%.*}" != "${QS_TESTED%.*}" ] && [ "$(printf '%s\n' "$QS_TESTED" "$qv" | sort -V | head -1)" = "$QS_TESTED" ]; then
        printf '    %s%s\n' "$D" "$(T "bar.quickshell_is_newer_than_ostrobar_has" version="$qv" tested="$QS_TESTED")"
        printf '    %s%s\n' "$(T "bar.if_something_looks_wrong_shows_why" command="qs log -p $HERE")" "$N"
    fi
fi

# The AUR helper: not in Arch's repositories, so it's built from the AUR once by hand.
aur_helper=""
for h in yay paru; do have "$h" && { aur_helper="$h"; break; }; done
if [ -n "$aur_helper" ]; then
    printf '\n  ✓ %s%s%s  %s(%s)%s\n' "$B" "$(T "bar.an_aur_helper")" "$N" "$D" "$aur_helper" "$N"
else
    printf '\n  ✗ %s\n' "$(T "bar.is_missing_the_aur_arch_user" helper="$B$(T "bar.an_aur_helper")$N")"
    echo "    $(T "bar.arch_s_own_repositories_don_t")"
    echo "    $(T "bar.package_from_there_and_an_aur")"
    echo "    $(T "bar.pacman_does_aur_packages_aren_t")"
    echo "    $(T "bar.yay_is_built_once_from_the")"
    if ask "    $(T "bar.install_yay_now")"; then
        tmp="$(mktemp -d)"
        if run sudo pacman -S --needed git base-devel \
            && run git clone --depth 1 https://aur.archlinux.org/yay-bin.git "$tmp/yay-bin" \
            && { printf '  %s$ cd %s && makepkg -si%s\n' "$D" "$tmp/yay-bin" "$N"; [ "$DRY" = 1 ] || (cd "$tmp/yay-bin" && makepkg -si); } \
            && { [ "$DRY" = 1 ] || have yay; }; then
            aur_helper=yay
            rm -rf "$tmp"
        else
            rm -rf "$tmp"
            echo "    $(T "bar.that_didn_t_work_the_message")"
            missing+=("$(T "bar.an_aur_helper_yay_or_paru")")
        fi
    else
        echo "    $(T "bar.later_by_hand_3")"
        echo "      sudo pacman -S --needed git base-devel"
        echo "      git clone https://aur.archlinux.org/yay-bin.git && cd yay-bin && makepkg -si"
        echo "    $(T "bar.without_one_pills_that_need_an")"
        missing+=("$(T "bar.an_aur_helper_yay_or_paru")")
    fi
fi

# ───────────────────────── 4. on to the rest ─────────────────────────
heading "$(T "bar.then_the_bar_itself")"
if [ "${#missing[@]}" -gt 0 ]; then
    T "bar.still_missing_2"; echo
    printf '  - %s\n' "${missing[@]}"
fi
if ! have python3 && [ "$DRY" = 0 ]; then
    T "bar.without_python_the_rest_can_t"; echo
    exit 1
fi
if [ "$WM" = hyprland ] && [ -z "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
    T "bar.you_re_not_in_hyprland_right"; echo
fi
T "bar.now_the_pills_the_theme_and"; echo
if ! ask "$(T "bar.go_on")"; then
    T "bar.later_install_sh_again"; echo
    exit 0
fi
cd "$HERE" || exit 1
args=()
[ "$DRY" = 1 ] && args+=(--dry-run)
if [ "$DRY" = 1 ] && ! have python3; then
    echo "  \$ python3 commands/install.py --dry-run   ($(T "bar.dry_run_python_isn_t_there"))"
    exit 0
fi
OSTROBAR_WM="$WM" exec python3 commands/install.py "${args[@]}"
