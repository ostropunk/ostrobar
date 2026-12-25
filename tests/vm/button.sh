# bash tests/vm/button.sh: buttons and switches for the user's own commands, several at once; and ⚙'s page for them.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; mkdir "$TEST_DIR/bin"; printf '#!/bin/sh\necho "$*" >>"%s/notifications"\n' "$TEST_DIR" >"$TEST_DIR/bin/notify-send"; chmod +x "$TEST_DIR/bin/notify-send"; export PATH=$TEST_DIR/bin:$PATH; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/commands-run"
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
# button_box N: the position and size of the Nth button. button_center N: its middle
button_box() { ostrobar bar pills | python3 -c 'import json, sys
tab = [tab for tab in json.load(sys.stdin) if tab["pill"] == "button"][int(sys.argv[1]) - 1]
print(*(round(tab[field]) for field in ("x", "y", "width", "height")))' "$1"; }
button_center() { local x y width height; read -r x y width height <<<"$(button_box "$1")"; echo $((x + width / 2)) $((y + height / 2)); }
# crop_button N: cuts out the Nth button as it is drawn. After that, end_colors prints the colours at both ends of its middle row, and has_color COLOUR tells whether that colour is anywhere in it
crop_button() { local x y; read -r x y CROP_WIDTH CROP_HEIGHT <<<"$(button_box "$1")"; grim -o Virtual-1 "$TEST_DIR/bar.png"; magick "$TEST_DIR/bar.png" -crop "${CROP_WIDTH}x$CROP_HEIGHT+$x+$y" +repage "$TEST_DIR/crop.png"; }
end_colors() { magick "$TEST_DIR/crop.png" -format "%[hex:u.p{1,$((CROP_HEIGHT / 2))}] %[hex:u.p{$((CROP_WIDTH - 2)),$((CROP_HEIGHT / 2))}]" info:; }
has_color() { magick "$TEST_DIR/crop.png" -format %c histogram:info: | grep -qi "#$1" && echo yes || echo no; }
TEXT_COLOR=E0E0E0 HOVER_COLOR=FFCC00 FOCUS_COLOR=336655
executed_commands() { paste -sd, "$TEST_DIR/commands-run"; }; notification_count() { grep -c "$1" "$TEST_DIR/notifications"; }; lamp_state() { [ -e "$TEST_DIR/lamp" ] && echo lit || echo dark; }
# button_tab_text N: what the Nth button is called, found with the keyboard
button_tab_text() { ostrobar bar focusPill button >/dev/null; sleep 0.4; for _ in $(seq 2 "$1"); do press_key $RIGHT; done; focused; press_key $ESC; }
# tab_to_and_count NAME: presses Tab until the keyboard is there
tab_to_and_count() { local attempts=0; until focused | grep -qF "$1" || [ $((attempts += 1)) -gt 150 ]; do press_key $TAB; done; focused | grep -cF "$1"; }
button_layout() { python3 -c 'import json, re, sys
bar = json.loads(re.sub(r"^\s*//.*", "", open(sys.argv[1]).read(), flags=re.M))["bar"]
print(" ".join(f"{row}:" + ",".join(entry["button"]["id"] for entry in bar.get(row, []) if isinstance(entry, dict) and "button" in entry) for row in ("left", "center", "right")))' "$CONFIG"; }
write_config <<C
{
    // mine
    "theme": "made/up",
    "bar": {
        "left": [
            // the first
            { "button": { "id": "files", "name": "Files", "icon": "folder", "on": "f=files; echo \${f} >>$TEST_DIR/commands-run" } },
            { "button": { "id": "lamp", "name": "Lamp", "icon": "💡", "on": "touch $TEST_DIR/lamp", "off": "rm $TEST_DIR/lamp", "check": "[ -e $TEST_DIR/lamp ]", "updateEverySeconds": 1 } },
            { "button": { "id": "plain", "on": "echo on >>$TEST_DIR/commands-run", "off": "echo off >>$TEST_DIR/commands-run; false" } }
        ],
        "center": [
            { "button": { "id": "root", "on": "$TEST_DIR/bin/root" } },
            { "button": { "id": "wipe", "on": "mv ~ /nowhere/at/all" } },
            { "button": { "id": "empty" } },
            { "button": { "id": "slow", "on": "echo slow-on >>$TEST_DIR/commands-run", "off": "echo slow-off >>$TEST_DIR/commands-run", "check": "true", "updateEverySeconds": 3600 } }
        ],
        "right": ["settings"]
    }
}
C
printf '#!/bin/sh\nsudo -n touch %s/rooted\n' "$TEST_DIR" >"$TEST_DIR/bin/root"; chmod +x "$TEST_DIR/bin/root"; touch ~/still-here
mkdir -p "$TEST_DIR/config/ostrobar/themes/made"; cat >"$TEST_DIR/config/ostrobar/themes/made/up.json" <<C
{ "name": "Made", "variant": "Up", "inherits": "everforest/dark", "colors": { "text": "#$TEXT_COLOR", "buttonText": "#$TEXT_COLOR", "buttonHover": "#$HOVER_COLOR", "focused": "#$FOCUS_COLOR" } }
C
record_focus; start_bar; sleep 1.5; screenshot Virtual-1 buttons
expect "all seven, one program" "$(ostrobar bar pills | grep -o '"pill":"button"' | wc -l) $(pgrep -xc ostrobar-button)" "7 1"

echo "== a button"
click $(button_center 1); click $(button_center 1); expect "each click runs it, \${…} and all" "$(wait_until executed_commands files,files)" "files,files"

echo "== a switch with a check"
expect "the switch says that it's off at the start" "$(button_tab_text 2)" "button: Lamp, off"; click $(button_center 2); expect "a click turns it on" "$(wait_until lamp_state lit)" lit; sleep 1; expect "and it says so" "$(button_tab_text 2)" "button: Lamp, on"; screenshot Virtual-1 button-on
move_cursor 900 600; sleep 0.5; crop_button 2; expect "the background is all of the tab's" "$(end_colors)" "$FOCUS_COLOR $FOCUS_COLOR"
crop_button 1; expect "a plain icon in the text's colour" "$(has_color "$TEXT_COLOR") $(has_color "$HOVER_COLOR")" "yes no"
move_cursor $(button_center 1); sleep 0.5; crop_button 1; expect "and in another under the pointer" "$(has_color "$TEXT_COLOR") $(has_color "$HOVER_COLOR")" "no yes"; screenshot Virtual-1 button-hover; move_cursor 900 600
rm "$TEST_DIR/lamp"; click $(button_center 2); expect "turned off behind its back: the click turns it on" "$(wait_until lamp_state lit)" lit
sleep 1; rm "$TEST_DIR/lamp"; sleep 2.5; expect "and left alone it shows it" "$(button_tab_text 2)" "button: Lamp, off"
click $(button_center 7); expect "on from the start: the first click is off" "$(wait_until executed_commands files,files,slow-off)" "files,files,slow-off"

echo "== one without"
click $(button_center 3); sleep 1; click $(button_center 3); expect "what was clicked last" "$(wait_until executed_commands files,files,slow-off,on,off)" "files,files,slow-off,on,off"
expect "it couldn't be turned off: still on, and that's told" "$(button_tab_text 3) $(wait_until 'notification_count "plain: the command"' 1)" "button: plain, on 1"

echo "== what isn't to happen"
expect "sudo asks for no password here, so nothing but the bar can stop the next one" "$(sudo -n true 2>/dev/null && echo yes)" yes
click $(button_center 4); expect "a script with sudo: no root" "$(wait_until 'notification_count "root: the command"' 1)" 1; expect_none "and it hasn't made its file" rooted "$TEST_DIR/bin/root" <(ls "$TEST_DIR")
click $(button_center 5); expect "one that takes the home away isn't run" "$(wait_until 'notification_count "wipe: this command is too dangerous.*mv ~ /nowhere"' 1) $(ls ~/still-here | wc -l)" "1 1"
click $(button_center 6); expect "a click on a button without a command shows a notification that says so" "$(wait_until 'notification_count "empty It has no command yet"' 1)" 1

echo "== ⚙"
ostrobar settings section pills >/dev/null; sleep 1; expect "one row for them all" "$(tab_to_and_count 'Buttons')" 1; press_key $SPACE; sleep 0.8; screenshot Virtual-1 button-settings
expect "the first one's place" "$(tab_to_and_count 'Place on the bar')" 1; press_key $SPACE; sleep 0.4; screenshot Virtual-1 button-places; press_key $DOWN $DOWN $ENTER; sleep 1.5; expect "to the right" "$(wait_until button_layout 'left:lamp,plain center:root,wipe,empty,slow right:files')" "left:lamp,plain center:root,wipe,empty,slow right:files"
expect "the comments stay" "$(grep -c '// mine\|// the first' "$CONFIG")" 2
press_key $ESC $ESC; ostrobar settings close >/dev/null; sleep 0.5; click $(button_center 1); sleep 1
ostrobar settings section pills >/dev/null; sleep 1; expect "the keyboard reaches 'Add one'" "$(tab_to_and_count 'Add one')" 1; press_key $SPACE; sleep 0.5; screenshot Virtual-1 button-add; expect "'Add one' asks where on the bar the button should be" "$(tab_to_and_count 'left')" 1; press_key $SPACE
expect "it's there, with an id of its own" "$(wait_until button_layout 'left:lamp,plain,1 center:root,wipe,empty,slow right:files')" "left:lamp,plain,1 center:root,wipe,empty,slow right:files"; sleep 1; screenshot Virtual-1 button-added
expect "the keyboard reaches the button that removes the new one" "$(tab_to_and_count 'Remove 1')" 1; press_key $SPACE; sleep 0.6; screenshot Virtual-1 button-warned; expect "it's asked first" "$(button_layout)" "left:lamp,plain,1 center:root,wipe,empty,slow right:files"
expect "the keyboard is on it, and says why" "$(focused | grep -c "If you don't, 1 is removed.*Keep it")" 1
expect "the keyboard reaches 'Remove it anyway'" "$(tab_to_and_count 'Remove it anyway')" 1; press_key $SPACE; expect "gone from the config, the others stay" "$(wait_until button_layout 'left:lamp,plain center:root,wipe,empty,slow right:files')" "left:lamp,plain center:root,wipe,empty,slow right:files"
ostrobar settings close >/dev/null; rm -f ~/still-here

echo "== three in one box, the middle one on"
write_config <<C
{ "theme": "made/up", "bar": { "left": [{ "box": [
    { "button": { "id": "before", "icon": "folder", "on": "true" } },
    { "button": { "id": "middle", "icon": "folder", "on": "true", "off": "true", "check": "true" } },
    { "button": { "id": "after", "icon": "folder", "on": "true" } }
] }] } }
C
move_cursor 900 600; sleep 3; crop_button 2; expect "all of its own part" "$(end_colors)" "$FOCUS_COLOR $FOCUS_COLOR"
crop_button 1; first_has_color=$(has_color $FOCUS_COLOR); crop_button 3; expect "and nothing of the others'" "$first_has_color $(has_color $FOCUS_COLOR)" "no no"
move_cursor $(button_center 1); sleep 0.5; screenshot Virtual-1 button-box; crop_button 1; first_has_color=$(has_color $HOVER_COLOR); crop_button 2; second_has_color=$(has_color $HOVER_COLOR); crop_button 3
expect "only the one under the pointer lights up" "$first_has_color $second_has_color $(has_color $HOVER_COLOR)" "yes no no"; move_cursor 900 600
finish 'button: sudo: ' 'button: wipe: this command is too dangerous'
