# Tab completion for the ostrobar command (bash; the installer links it as
# ~/.local/share/bash-completion/completions/ostrobar). The targets and functions come from the
# running bar (qs ipc show), so your own pills' commands complete too.
_ostrobar() {
    local cur=${COMP_WORDS[COMP_CWORD]} dir show
    dir=$(cd "$(dirname "$(readlink -f "$(command -v ostrobar)")")/.." 2>/dev/null && pwd)
    show=$(qs -p "$dir" ipc show 2>/dev/null)
    if [ "$COMP_CWORD" -eq 1 ]; then
        local targets
        targets=$(awk '/^target /{ print $2 }' <<<"$show")
        COMPREPLY=($(compgen -W "$targets check keys report restart fetch install log commands help" -- "$cur"))
    elif [ "$COMP_CWORD" -eq 2 ]; then
        local fns
        fns=$(awk -v t="${COMP_WORDS[1]}" '/^target /{ on = ($2 == t) } on && /function/ {
            sub(/^ *function /, ""); sub(/\(.*/, ""); print }' <<<"$show")
        COMPREPLY=($(compgen -W "$fns" -- "$cur"))
    elif [ "$COMP_CWORD" -eq 3 ]; then          # the values some commands take
        local words="" t
        case "${COMP_WORDS[1]} ${COMP_WORDS[2]}" in
            "theme set")            # the bar's themes and yours: scheme/variant, and each scheme alone
                for t in "$dir"/themes/*/*.json "${XDG_CONFIG_HOME:-$HOME/.config}"/ostrobar/themes/*/*.json; do
                    [ -f "$t" ] || continue
                    local variant=${t##*/} scheme=${t%/*}
                    scheme=${scheme##*/}
                    words+=" $scheme $scheme/${variant%.json}"
                done
                words=$(tr ' ' '\n' <<<"$words" | sort -u) ;;
            "lang set")             words=$(cd "$dir/languages" 2>/dev/null && ls *.json | sed 's/\.json$//') ;;
            "mode set"|"mode toggle")
                words="$(python3 -I -c 'import sys; sys.path.insert(0, sys.argv[1]); from needs import load_config
print(" ".join((load_config().get("modes") or {}).keys()))' "$dir/elements/scripts" 2>/dev/null)"
                [ "${COMP_WORDS[2]}" = set ] && words+=" off auto" ;;
            "settings section")     words="theme look access captures bar keys dateTime units pills apps rules wallpaper" ;;
            "capture shot")         words="area window screen" ;;
            "launcher mode")        words="apps emoji symbols kaomoji clipboard" ;;
        esac
        COMPREPLY=($(compgen -W "$words" -- "$cur"))
    fi
}
complete -F _ostrobar ostrobar
