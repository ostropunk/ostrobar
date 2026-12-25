# Completes ostrobar's commands in bash when you press Tab. It asks the running bar, so the commands of your own pills are included.
_ostrobar() {
    local cur=${COMP_WORDS[COMP_CWORD]} share=${OSTROBAR_SHIPPED:-/usr/share/ostrobar} words="" file
    local own=${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar
    if [ "$COMP_CWORD" -eq 1 ]; then
        words="$(ostrobar commands 2>/dev/null | cut -d' ' -f1) commands setup prompter fetch report restart log"
    elif [ "${COMP_WORDS[1]}" = setup ]; then
        words="--dry-run --undo --status --accessibility --capture --lens --add --add-services --remove --pill"
    elif [ "${COMP_WORDS[1]}" = fetch ]; then
        words="--loop --print --spin --theme --width --turns --seconds --tilt --yaw --help"
    elif [ "$COMP_CWORD" -eq 2 ]; then
        words=$(ostrobar "${COMP_WORDS[1]}" 2>/dev/null | cut -d' ' -f2)
    elif [ "$COMP_CWORD" -eq 3 ]; then
        case "${COMP_WORDS[1]} ${COMP_WORDS[2]}" in
            "lang set") for file in "$share"/languages/*.json; do file=${file##*/}; words+=" ${file%.json}"; done ;;
            "theme set") ;;
            # The bar lists the values that a command accepts, such as "true | false".
            *) words=$(ostrobar "${COMP_WORDS[1]}" 2>/dev/null | sed -n "s/^${COMP_WORDS[1]} ${COMP_WORDS[2]} //p" | tr '|' '\n' | grep -v '[][<>]') ;;
        esac
    fi
    if [ "${COMP_WORDS[COMP_CWORD-1]}" = --theme ] || [ "${COMP_WORDS[*]:1:2}" = "theme set" ]; then
        for file in "$share"/themes/*/*.json "$own"/themes/*/*.json; do
            [ -f "$file" ] && file=${file%.json} && words+=" $(basename "${file%/*}")/${file##*/}"
        done
    fi
    mapfile -t COMPREPLY < <(compgen -W "$words" -- "$cur")
}
complete -F _ostrobar ostrobar
