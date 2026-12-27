# bash tests/vm/keymap.sh: ⚙'s keys, changed by pressing them, and the bar's shortcuts in Hyprland. Hyprland's own config gets a line
# for the test, and is put back.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
HYPRLAND_CONFIG=~/.config/hypr/hyprland.lua
. "$(dirname "$0")/probe.sh"
cp "$HYPRLAND_CONFIG" "$TEST_DIR/hyprland.before"
at_end 'cat "$TEST_DIR/hyprland.before" >"$HYPRLAND_CONFIG"; timeout 5 hyprctl reload >/dev/null'
mkdir -p "$TEST_DIR/config/hypr"; cp "$HYPRLAND_CONFIG" "$TEST_DIR/config/hypr/"
KEYS_FILE=$TEST_DIR/config/ostrobar/keys.json SHORTCUTS_FILE=$TEST_DIR/state/ostrobar/keys/hyprland.lua F8=66 F9=67 SUPER=125
saved_keys() { python3 - "$KEYS_FILE" "$1" "$2" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"^\s*//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2], {}).get(sys.argv[3])))
P
}
bar_shortcuts() { timeout 5 hyprctl binds -j | python3 -c 'import json, sys; print(" ".join(sorted(binding["key"] + "=" + binding["description"].removeprefix("ostrobar ") for binding in json.load(sys.stdin) if binding["description"].startswith("ostrobar "))))'; }
# Waits up to 5 s for a value
write_config <<<'{ "theme": "nord/dark", "bar": { "left": ["launcher"], "right": ["settings"] } }'
start_bar; record_focus; TAB_LIMIT=90

echo "== Hyprland doesn't read the bar's yet"
expect "its file is there" "$(grep -c 'launcher toggle' "$SHORTCUTS_FILE")" 1; expect "Hyprland has none of it" "$(bar_shortcuts)" ""
expect "nor is that a mistake" "$(ostrobar config problems)" none
ostrobar settings section keys; sleep 1; screenshot Virtual-1 keys; tab_to "button: Copy"; press_key $SPACE; sleep 0.6; INCLUDE_LINE=$(timeout 5 wl-paste -n)
expect "the line it needs, copied" "$(grep -c '^pcall(dofile, .*/ostrobar/keys/hyprland.lua")$' <<<"$INCLUDE_LINE")" 1
# One key with two shortcuts, one for when it is pressed and one for when it is released
echo 'hl.bind("SUPER + F10", hl.dsp.exec_cmd("true start")); hl.bind("SUPER + F10", hl.dsp.exec_cmd("true stop"), { release = true })' >>"$HYPRLAND_CONFIG"
press_key $ESC $ESC; echo "$INCLUDE_LINE" | tee -a "$TEST_DIR/config/hypr/hyprland.lua" >>"$HYPRLAND_CONFIG"; timeout 5 hyprctl reload >/dev/null

echo "== now it does"
expect "Hyprland has two shortcuts with the same key" "$(timeout 5 hyprctl binds -j | grep -c '"key": "F10"')" 2
expect "the launcher's is there" "$(wait_until bar_shortcuts "space=launcher.toggle")" "space=launcher.toggle"
press_key $SUPER+$SPACE; sleep 0.8; expect "and opens it" "$(card_state)" '"open":"full"'; press_key $ESC; sleep 0.5; expect "Esc closes the launcher that the shortcut opened" "$(card_state)" ""
expect "one that Hyprland has for another is said" "$(ostrobar config problems | grep -c 'Super+b, for bar.toggleKeyboard, already runs qs ')" 1; expect "with a free one" "$(ostrobar config problems | grep -c 'is not in use, so you can use it for bar.toggleKeyboard')" 1
expect "nobody's file is written by looking" "$([ -e "$KEYS_FILE" ] && echo there)" ""
echo '{ "bar": { "bar.nonsense": ["x"] } }' >"$KEYS_FILE"; sleep 1.5; expect "one more that's wrong" "$(ostrobar config problems | grep -c nonsense)" 1
logged_mistakes=$(grep -a 'keys.json' "$BAR_LOG" | sort); expect "the mistakes in keys.json are in the log, each of them once" "$([ -n "$logged_mistakes" ] && echo some) $(uniq -d <<<"$logged_mistakes")" "some "; rm "$KEYS_FILE"; sleep 1.5

echo "== one more by pressing it"
ostrobar settings section keys; sleep 1; tab_to "button: Add a key to Next bar on the screen"; take_announcements >/dev/null
press_key $SPACE; expect "it's asked for" "$(take_announcements)" "Press a key…"; screenshot Virtual-1 listening; press_key $ESC; expect "Esc gives it up, and only that" "$([ -e "$KEYS_FILE" ] && echo there) $(card_state | grep -o full)" " full"
press_key $SPACE; press_key $F9; sleep 0.8; expect "F9 is saved beside F6 for the next bar" "$(saved_keys bar bar.nextBar)" '["F6", "F9"]'; expect "the others are as they were" "$(saved_keys bar bar.left)" null
tab_to "button: Remove F9 from Next bar on the screen"; press_key $SPACE; sleep 0.8; expect "and not any more" "$(saved_keys bar bar.nextBar)" '["F6"]'
tab_to "button: F6 is the only key for Next bar on the screen, so it can't be removed"; press_key $SPACE; sleep 0.8; expect "the only one stays" "$(saved_keys bar bar.nextBar)" '["F6"]'
tab_to "button: Add a key to Open the launcher"; press_key $SPACE; press_key $SUPER+$F8; sleep 0.8; expect "one for the desktop" "$(saved_keys hyprland launcher.toggle)" '["Super+Space", "Super+F8"]'
expect "Hyprland has it at once" "$(wait_until bar_shortcuts "F8=launcher.toggle space=launcher.toggle")" "F8=launcher.toggle space=launcher.toggle"
screenshot Virtual-1 changed; press_key $ESC $ESC; press_key $SUPER+$F8; sleep 0.8; expect "and it works" "$(card_state | grep -o full)" full; press_key $ESC
ostrobar settings section keys; sleep 0.8; tab_to "button: Add a key to Remove from the clipboard history"; expect "Hyprland's other keys, with the arrows" "$(move_focus_to "Super+Q" | grep -o "Super+Q: kitty")" "Super+Q: kitty"; screenshot Virtual-1 others; press_key $ESC $ESC

finish 'Super\+b, for bar\.toggleKeyboard, already runs qs' 'is not in use, so you can use it for bar\.toggleKeyboard' 'no action called "bar\.nonsense"'
