# bash tests/vm/prompter.sh: the prompter: its keys and commands, that captures don't show it, and what it costs.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
# hidden_count SAID: how many of the announcements say that captures don't show the text, with a black box or without
hidden_count() { echo $(($(said_count "$1" "$(language_text prompter_nobody_sees)") + $(said_count "$1" "$(language_text prompter_black_box)"))); }
strip_layer() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-capture-check'; }
prompter_layer() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-private-prompter'; }
write_speech() { python3 -c 'for part in range(1, 5): print("\n".join(f"This is made-up line {line} of part {part} in a speech that nobody will ever hold." for line in range(1, 9)) + "\n")' >"$TEST_DIR/speech.txt"; }
open_prompter() { "$BIN" prompter "$@" "$TEST_DIR/speech.txt" >>"$TEST_DIR/prompter.log" 2>&1 & PROMPTER_PID=$!; disown; }
close_prompter() { ostrobar prompter close; wait_until prompter_layer 0 >/dev/null; }
at_end 'pkill -x ostrobar-prompt'
write_speech; write_config <<<'{ "bar": { "left": ["workspaces"], "right": ["clock"] }, "prompter": { "countdown": 0 } }'; start_bar; record_focus

echo "== it opens and is checked"
open_prompter; expect_soon "the prompter is on the screen" prompter_layer 1; expect_soon "the strip is there while it looks" strip_layer 1
sleep 6; said=$(take_announcements); expect "it has found out what others see" "$(hidden_count "$said")" 1; echo "     it said: $said"
expect "the first time, it warns about other screens" "$(said_count "$said" "$(language_text prompter_mirror_warning)")" 1
expect "the strip is gone" "$(strip_layer)" 0
# In a capture, neither the box's background nor its text is seen. The picture is compared with one after the prompter has closed.
grim -g "480,0 960x200" "$TEST_DIR/open.png"; close_prompter; sleep 1; grim -g "480,0 960x200" "$TEST_DIR/closed.png"
if [ "$(said_count "$said" "$(language_text prompter_nobody_sees)")" = 1 ]; then expect "a capture is the same with it and without it" "$(magick compare -metric AE -fuzz 3% "$TEST_DIR/open.png" "$TEST_DIR/closed.png" null: 2>&1 | awk '{ print ($1 < 200) }')" 1
else expect "a capture shows a black box" "$(magick "$TEST_DIR/open.png" -format '%[fx:maxima < 0.02 ? 1 : 0]' info:)" 1; fi

echo "== keys and commands"
open_prompter; sleep 6; take_announcements >/dev/null
press_key $RIGHT; expect "a key makes it faster" "$(take_announcements | grep -c '140 words per minute')" 1
ostrobar prompter slower; sleep 0.5; expect "a command makes it slower" "$(take_announcements | grep -c '130 words per minute')" 1
press_key $SPACE; sleep 2; expect "nothing is said while it runs" "$(take_announcements)" ""
read_cpu_ticks() { awk '{ print $14 + $15 }' "/proc/$(pgrep -x ostrobar-prompt)/stat"; }
ticks_before=$(read_cpu_ticks); sleep 20; used=$(($(read_cpu_ticks) - ticks_before)); echo "     it used $((used * 1000 / 20 / $(getconf CLK_TCK))) ms of processor time a second while it scrolled"
expect "it costs less than 2 % of a core" "$((used * 100 < 2 * 20 * $(getconf CLK_TCK)))" 1
press_key $SPACE; expect "it says that it is paused" "$(take_announcements | grep -c "$(language_text prompter_paused)")" 1

echo "== a recording that goes past the compositor"
press_key $SPACE; bash -c 'exec -a gpu-screen-recorder python3 -c "import time; time.sleep(300)" -w DP-1' & RECORDER_PID=$!
sleep 3; expect "the text stops, and the user is told" "$(said_count "$(take_announcements)" "$(language_text prompter_is_recorded)")" 1
press_key $SPACE; expect "the first press asks" "$(said_count "$(take_announcements)" "$(language_text prompter_press_again)")" 1
kill $RECORDER_PID; sleep 3; expect "when the recording has ended, the text is hidden again" "$(hidden_count "$(take_announcements)")" 1

echo "== Hyprland reads its config again"
timeout 5 hyprctl reload >/dev/null; sleep 6; expect "it is checked again" "$(hidden_count "$(take_announcements)")" 1
press_key $ESC; expect_soon "Esc closes it" prompter_layer 0

echo "== another screen shows the same picture"
write_speech; open_prompter; sleep 6; expect "the warning about other screens came only the first time" "$(said_count "$(take_announcements)" "$(language_text prompter_mirror_warning)")" 0
press_key $SPACE; timeout 5 hyprctl output create headless COPY-1 >/dev/null
expect_soon "a new screen makes it look again, without the text" strip_layer 1; sleep 6; take_announcements >/dev/null
timeout 5 hyprctl eval 'hl.monitor({output="COPY-1", mode="1920x1080", position="auto", scale=1, mirror="Virtual-1"})' >/dev/null
expect_soon "it looks again when the screen becomes a copy" strip_layer 1; sleep 6; expect "the text is taken away, and the user is told why" "$(($(said_count "$(take_announcements)" "$(language_text prompter_is_mirrored)") > 0))" 1; screenshot Virtual-1 mirrored
remove_screen COPY-1; press_key $ESC; expect_soon "Esc closes it here too" prompter_layer 0

echo "== without a text"
: >"$TEST_DIR/speech.txt"; take_announcements >/dev/null; open_prompter; sleep 6; expect "it only says that there is no text" "$(take_announcements)" "$(language_text prompter_empty | sed 's/{key}/Ctrl+v/')"
press_key $ESC; expect_soon "and closes" prompter_layer 0; write_speech

echo "== nobody hides it"
# Without Hyprland's address, the prompter can't ask for the rule. The bar has ended, and Hyprland has forgotten its rule.
stop_bar; timeout 5 hyprctl reload >/dev/null; sleep 1; HYPRLAND_INSTANCE_SIGNATURE='' open_prompter; sleep 6
expect "it says that others would see the text" "$(said_count "$(take_announcements)" "$(language_text prompter_others_would_see)")" 1
grim -g "480,0 960x200" "$SCREENSHOT_DIR/others-would-see.png"; press_key $SPACE $SPACE; sleep 1; grim -g "480,0 960x200" "$SCREENSHOT_DIR/started-anyway.png"
expect "the text came only after the second press" "$(magick compare -metric AE -fuzz 10% "$SCREENSHOT_DIR/others-would-see.png" "$SCREENSHOT_DIR/started-anyway.png" null: 2>&1 | awk '{ print ($1 > 2000) }')" 1
press_key $ESC; expect_soon "and Esc closes it" prompter_layer 0
expect "no prompter is open, so a command says so" "$(ostrobar prompter toggle)" "ostrobar prompter: no prompter is open"
cat "$TEST_DIR/prompter.log"
finish
