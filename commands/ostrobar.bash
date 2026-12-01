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
        COMPREPLY=($(compgen -W "$targets check report restart install log commands help" -- "$cur"))
    elif [ "$COMP_CWORD" -eq 2 ]; then
        local fns
        fns=$(awk -v t="${COMP_WORDS[1]}" '/^target /{ on = ($2 == t) } on && /function/ {
            sub(/^ *function /, ""); sub(/\(.*/, ""); print }' <<<"$show")
        COMPREPLY=($(compgen -W "$fns" -- "$cur"))
    fi
}
complete -F _ostrobar ostrobar
