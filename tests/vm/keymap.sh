# bash tests/vm/keymap.sh: ⚙'s keys, changed by pressing them, and the bar's shortcuts in Hyprland. Hyprland's own config gets a line
# for the test, and is put back.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
HYPR=~/.config/hypr/hyprland.lua
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
cp "$HYPR" "$T/hyprland.before"
trap 'end; kill $LISTENS 2>/dev/null; cat "$T/hyprland.before" >"$HYPR"; timeout 5 hyprctl reload >/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/hypr"; cp "$HYPR" "$T/config/hypr/"
KEYS=$T/config/ostrobar/keys.json FILE=$T/state/ostrobar/keys/hyprland.lua F8=66 F9=67 SUPER=125
keys() { python3 - "$KEYS" "$1" "$2" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"^\s*//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2], {}).get(sys.argv[3])))
P
}
ours() { timeout 5 hyprctl binds -j | python3 -c 'import json, sys; print(" ".join(sorted(b["key"] + "=" + b["description"].removeprefix("ostrobar ") for b in json.load(sys.stdin) if b["description"].startswith("ostrobar "))))'; }
# Waits up to 5 s for a value
soon() { n=0; until [ "$($1)" = "$2" ] || [ $((n += 1)) -gt 25 ]; do sleep 0.2; done; $1; }
config <<<'{ "theme": "nord/dark", "bar": { "left": ["launcher"], "right": ["settings"] } }'
begin; listen; TABS=90

echo "== Hyprland doesn't read the bar's yet"
ok "its file is there" "$(grep -c 'launcher toggle' "$FILE")" 1; ok "Hyprland has none of it" "$(ours)" ""
ok "nor is that a mistake" "$(o config problems)" none
o settings section keys; sleep 1; shot Virtual-1 keys; to "button: Copy"; key $SPACE; sleep 0.6; LINE=$(timeout 5 wl-paste -n)
ok "the line it needs, copied" "$(grep -c '^pcall(dofile, .*/ostrobar/keys/hyprland.lua")$' <<<"$LINE")" 1
key $ESC $ESC; echo "$LINE" | tee -a "$T/config/hypr/hyprland.lua" >>"$HYPR"; timeout 5 hyprctl reload >/dev/null

echo "== now it does"
ok "the launcher's is there" "$(soon ours "space=launcher.toggle")" "space=launcher.toggle"
key $SUPER+$SPACE; sleep 0.8; ok "and opens it" "$(open)" '"open":"full"'; key $ESC; sleep 0.5; ok "closed" "$(open)" ""
ok "one that Hyprland has for another is said" "$(o config problems | grep -c 'Super+b, for bar.nav, already runs qs ')" 1; ok "with a free one" "$(o config problems | grep -c 'is not in use, so you can use it for bar.nav')" 1
ok "nobody's file is written by looking" "$([ -e "$KEYS" ] && echo there)" ""
echo '{ "bar": { "bar.nonsense": ["x"] } }' >"$KEYS"; sleep 1.5; ok "one more that's wrong" "$(o config problems | grep -c nonsense)" 1
ok "each is in the log once" "$(grep -a 'keys.json' "$LOG" | sed 's/.*keys.json:/keys.json:/' | sort | uniq -d)" ""; rm "$KEYS"; sleep 1.5

echo "== one more by pressing it"
o settings section keys; sleep 1; to "button: Add a key to Next bar on the screen"; announced >/dev/null
key $SPACE; ok "it's asked for" "$(announced)" "Press a key…"; shot Virtual-1 listening; key $ESC; ok "Esc gives it up, and only that" "$([ -e "$KEYS" ] && echo there) $(open | grep -o full)" " full"
key $SPACE; key $F9; sleep 0.8; ok "F9" "$(keys bar bar.nextBar)" '["F6", "F9"]'; ok "the others are as they were" "$(keys bar bar.left)" null
to "button: Remove F9 from Next bar on the screen"; key $SPACE; sleep 0.8; ok "and not any more" "$(keys bar bar.nextBar)" '["F6"]'
to "button: F6 is the only key for Next bar on the screen, so it can't be removed"; key $SPACE; sleep 0.8; ok "the only one stays" "$(keys bar bar.nextBar)" '["F6"]'
to "button: Add a key to Open the launcher"; key $SPACE; key $SUPER+$F8; sleep 0.8; ok "one for the desktop" "$(keys hyprland launcher.toggle)" '["Super+Space", "Super+F8"]'
ok "Hyprland has it at once" "$(soon ours "F8=launcher.toggle space=launcher.toggle")" "F8=launcher.toggle space=launcher.toggle"
shot Virtual-1 changed; key $ESC $ESC; key $SUPER+$F8; sleep 0.8; ok "and it works" "$(open | grep -o full)" full; key $ESC
o settings section keys; sleep 0.8; to "button: Add a key to Remove from the clipboard history"; ok "Hyprland's other keys, with the arrows" "$(reach "Super+Q" | grep -o "Super+Q: kitty")" "Super+Q: kitty"; shot Virtual-1 others; key $ESC $ESC

ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "CRITICAL|panick|^error|didn't" "$LOG" | cut -c1-150 | head -5
echo "$BAD failed"
