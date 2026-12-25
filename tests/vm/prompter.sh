# bash tests/vm/prompter.sh: the prompter: its keys and commands, the setting that hides it in captures, and what it costs.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
# prompter_layer NAME: how many layers have exactly this name
prompter_layer() { timeout 5 hyprctl layers | grep -cE "namespace: ${1:-ostrobar-private-prompter}(,|\$)"; }
# prompter_area [LAYER]: where the box is on the screen, as "x,y WIDTHxHEIGHT"
prompter_area() {
    timeout 5 hyprctl layers -j | python3 -c 'import json, sys
for screen in json.load(sys.stdin).values():
    for layers in screen["levels"].values():
        for layer in layers:
            if layer["namespace"] == sys.argv[1]: print("{x},{y} {w}x{h}".format(**layer))' "${1:-ostrobar-private-prompter}"
}
# prompter_picture NAME: what a capture shows where the box is or was
prompter_picture() { rm -f "$SCREENSHOT_DIR/$1.png"; grim -g "$AREA" "$SCREENSHOT_DIR/$1.png"; }
# is_hidden_in NAME: "hidden" or "shown" in this picture, compared with the one without the box. Something else if a picture is missing.
is_hidden_in() {
    [ -s "$SCREENSHOT_DIR/without.png" ] && [ -s "$SCREENSHOT_DIR/$1.png" ] || { echo "no picture"; return; }
    if [ "$(is_black "$1")" = 1 ] || [ "$(changed_pixels without "$1")" -lt 200 ]; then echo hidden; else echo shown; fi
}
# changed_pixels NAME NAME: how many pixels differ clearly between two pictures
changed_pixels() { magick compare -metric AE -fuzz 10% "$SCREENSHOT_DIR/$1.png" "$SCREENSHOT_DIR/$2.png" null: 2>&1 | awk '{ printf "%d", $1 }'; }
is_black() { magick "$SCREENSHOT_DIR/$1.png" -format '%[fx:maxima < 0.02 ? 1 : 0]' info:; }
write_speech() { python3 -c 'for part in range(1, 5): print("\n".join(f"This is made-up line {line} of part {part} in a speech that nobody will ever hold." for line in range(1, 9)) + "\n")' >"$TEST_DIR/speech.txt"; }
open_prompter() { "$BIN" prompter "$@" "$TEST_DIR/speech.txt" >>"$TEST_DIR/prompter.log" 2>&1 & PROMPTER_PID=$!; disown; }
close_prompter() { ostrobar prompter close; wait_until prompter_layer 0 >/dev/null; }
at_end 'pkill -x ostrobar-prompt'
write_speech
# write_settings PROMPTER: the bar stays the same, so that only the prompter differs between the pictures
write_settings() { write_config <<<'{ "bar": { "left": ["workspaces"], "right": ["clock"] }, "prompter": '"$1 }"; }
write_settings '{ "countdown": 0 }'; start_bar; record_focus

echo "== hidden in captures from the start"
open_prompter; expect_soon "the prompter is on the screen" prompter_layer 1; sleep 1; AREA=$(prompter_area); close_prompter; sleep 0.5; prompter_picture without
read -r screen_width screen_height < <(timeout 5 hyprctl monitors -j | python3 -c 'import json, sys; screen = json.load(sys.stdin)[0]; print(int(screen["width"] / screen["scale"]), int(screen["height"] / screen["scale"]))')
expect "it is in the middle, and half as wide as the screen" "${AREA%x*}" "$((screen_width / 4)),0 $((screen_width / 2))"
take_announcements >/dev/null; open_prompter; expect_soon "it opens again" prompter_layer 1; sleep 1
expect "it says what the setting is" "$(take_announcements | grep -cF "$(language_text prompter_is_hidden)")" 1
# With the plugin a capture shows what is behind the box, and without it a black box. The last part proves that the same picture finds the box.
prompter_picture hidden; expect "a capture doesn't show it" "$(is_hidden_in hidden)" hidden
timeout 5 hyprctl reload >/dev/null; sleep 2
prompter_picture reloaded; expect "nor after Hyprland has read its config again" "$(is_hidden_in reloaded)" hidden
close_prompter

echo "== keys and commands"
open_prompter; expect_soon "it opens a third time" prompter_layer 1; sleep 1; take_announcements >/dev/null
press_key $RIGHT; expect "a key makes it faster" "$(take_announcements | grep -c '140 words per minute')" 1
ostrobar prompter slower; sleep 0.5; expect "a command makes it slower" "$(take_announcements | grep -c '130 words per minute')" 1
press_key $SPACE; sleep 2; expect "nothing is said while it runs" "$(take_announcements)" ""
read_cpu_ticks() { awk '{ print $14 + $15 }' "/proc/$(pgrep -x ostrobar-prompt)/stat"; }
ticks_before=$(read_cpu_ticks); sleep 20; used=$(($(read_cpu_ticks) - ticks_before)); echo "     it used $((used * 1000 / 20 / $(getconf CLK_TCK))) ms of processor time a second while it scrolled"
expect "it costs less than 2 % of a core" "$((used * 100 < 2 * 20 * $(getconf CLK_TCK)))" 1
press_key $SPACE; expect "it says that it is paused" "$(take_announcements | grep -c "$(language_text prompter_paused)")" 1
press_key $ESC; expect_soon "Esc closes it" prompter_layer 0

echo "== without a text"
: >"$TEST_DIR/speech.txt"; open_prompter; expect_soon "it opens" prompter_layer 1; sleep 1; take_announcements >/dev/null
press_key $SPACE; expect "the start key does nothing" "$(take_announcements)" ""
press_key $ESC; expect_soon "Esc closes it here too" prompter_layer 0; write_speech

echo "== shown in captures"
write_settings '{ "countdown": 0, "hiddenInCaptures": false }'; take_announcements >/dev/null
open_prompter; expect_soon "it opens under another name" "prompter_layer ostrobar-prompter" 1; sleep 1
expect "it says so" "$(take_announcements | grep -cF "$(language_text prompter_is_shown)")" 1
prompter_picture shown; expect "a capture shows it" "$(is_hidden_in shown)" shown
press_key $ESC; expect_soon "Esc closes it" "prompter_layer ostrobar-prompter" 0

echo "== it can't be hidden"
write_settings '{}'; HYPRLAND_INSTANCE_SIGNATURE='' open_prompter; sleep 2; expect "it doesn't open" "$(prompter_layer '.*prompter')" 0
expect "it says why" "$(grep -c "can't be hidden in captures" "$TEST_DIR/prompter.log")" 1
write_settings '{}'; "$BIN" prompter --screen NOPE "$TEST_DIR/speech.txt" 2>>"$TEST_DIR/prompter.log"; expect "a screen that isn't there is a failure" $? 1
expect "no prompter is open, so a command says so" "$(ostrobar prompter toggle)" "ostrobar prompter: no prompter is open"
cat "$TEST_DIR/prompter.log"
finish
