# bash tests/vm/lens.sh: the magnifying glass around the cursor. The real plugin is loaded into the VM's Hyprland. It has to be built in
# ~/dev/lens (LENS=…): it is a repository of its own, ostrobar-cursor-lens, with a test of its own for what it draws.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
SO=${LENS:-$HOME/dev/lens}/ostrobar-cursor-lens.so; [ -e "$SO" ] || { echo "no $SO"; exit 1; }
h() { timeout 5 hyprctl "$@"; }
trap 'end; kill $LISTENS 2>/dev/null; h plugin unload "$SO" >/dev/null; h reload >/dev/null; rm -rf "${T:?}"' EXIT
h plugin unload "$SO" >/dev/null
# The terminal that the install button opens writes what it was told to run
mkdir "$T/bin"; printf '#!/bin/sh\necho "$*" >>%s/ran\n' "$T" >"$T/bin/kitty"; chmod +x "$T/bin/kitty"; export PATH=$T/bin:$PATH TERMINAL=kitty
bar='"bar": { "left": ["clock"], "right": ["settings"] }, "theme": "nord/dark", "language": "en"'
its() { h cursorlens | python3 -c 'import json, sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1" 2>/dev/null; }
border() { h getoption plugin:cursor_lens:border_color; }

echo "== without the plugin"
config <<<"{ $bar }"; begin; listen; TABS=60
ok "it says so" "$(o lens state)" none; ok "and how to get it" "$(o lens toggle)" "ostrobar: the lens isn't installed (ostrobar setup --lens)"
o settings section access; sleep 1.5; shot Virtual-1 lens-missing
to "button: Install the magnifying glass…"; key $SPACE; ok "the button runs the set-up" "$(soon 'grep -c -- --lens "$T/ran"' 1)" 1

echo "== the plugin"
h plugin load "$SO" >/dev/null; ok "the bar finds it" "$(soon 'o lens state' off)" off
sleep 1; ok "without settings of the bar's, Hyprland's hold" "$(its zoom) $(its size)" "2.0 320"
o settings section access; sleep 1.5; to "switch: Magnifying glass around the cursor*"; key $SPACE; ok "the switch turns it on" "$(soon 'o lens state' on)" on; shot Virtual-1 lens-on
h cursorlens off >/dev/null; sleep 1; ok "⚙ follows what others do" "$(shot Virtual-1 lens-off; cmp -s "$SHOTS/lens-on.png" "$SHOTS/lens-off.png" && echo same || echo changed)" changed
to "*Enlargement*"; key $RIGHT $RIGHT; ok "enlarges more" "$(soon 'its zoom' 2.5)" 2.5; ok "and it's in the config" "$(says lens)" '{"zoom": 2.5}'
to "switch: Show it in screenshots*"; key $SPACE; ok "seen in captures" "$(soon 'its inCaptures' True)" True; shot Virtual-1 lens-settings; key $ESC $ESC

echo "== the config"
config <<<"{ $bar, \"lens\": { \"size\": 400, \"color\": \"accent\" } }"
ok "what is gone is as before, and the rest is set" "$(soon 'echo $(its zoom) $(its size) $(its inCaptures)' '2.0 400 False')" "2.0 400 False"
was=$(border); config <<<"{ $bar, \"lens\": { \"size\": 400, \"color\": \"#ff0000\" } }"; sleep 1.5; ok "the border's colour" "$([ "$was" = "$(border)" ] && echo same || echo changed)" changed
h reload >/dev/null; ok "it's there after Hyprland reads its config again" "$(soon 'its size' 400)" 400
o lens on; ok "the command" "$(o lens state)" on; o lens toggle; ok "and back" "$(o lens state)" off
h plugin unload "$SO" >/dev/null; ok "the bar notices that it's gone" "$(o lens state)" none
end; ok "nothing in the log" "$(grep -vi 'gtk-\|mesa\|libEGL\|dconf' "$LOG" | grep -ci 'lens')" 0
[ $BAD = 0 ] || tail -20 "$LOG"
echo "$BAD failed"; [ $BAD = 0 ]
