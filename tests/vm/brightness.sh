# bash tests/vm/brightness.sh: the screen's and the keyboard's light, with made-up lights and a stand-in for busctl.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; pkill -x kitty; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
CLASS_DIR=$TEST_DIR/sys/class; SCREEN_DIR=$CLASS_DIR/backlight/intel_backlight KEYBOARD_DIR=$CLASS_DIR/leds/x::kbd_backlight; export OSTROBAR_SYS=$TEST_DIR/sys
mkdir -p "$TEST_DIR/bin" "$SCREEN_DIR" "$KEYBOARD_DIR" "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/giver" "$TEST_DIR/config/ostrobar/pills/"
echo 19200 >"$SCREEN_DIR/max_brightness"; echo 9600 >"$SCREEN_DIR/brightness"; echo 3 >"$KEYBOARD_DIR/max_brightness"; echo 1 >"$KEYBOARD_DIR/brightness"
cat >"$TEST_DIR/bin/busctl" <<B
#!/bin/sh
# … call org.freedesktop.login1 SESSION INTERFACE SetBrightness ssu CLASS NAME LEVEL
case "\$*" in *" SetBrightness ssu "*) shift \$((\$# - 3)); echo "\$3" >"$CLASS_DIR/\$1/\$2/brightness" ;; *) exec $(command -v busctl) "\$@" ;; esac
B
chmod +x "$TEST_DIR/bin/busctl"; export PATH=$TEST_DIR/bin:$PATH
screen_percent() { echo $(($(cat "$SCREEN_DIR/brightness") / 192)); }
keyboard_level() { cat "$KEYBOARD_DIR/brightness"; }
# configure_brightness [AUTOMATION]: writes a config
configure_brightness() { write_config <<<"{ \"bar\": { \"left\": [\"brightness\", \"giver\"] }, \"hoverPeek\": true, \"extras\": { \"brightness.screen\": true }, \"automations\": [${1:-}] }"; }
configure_brightness
record_focus; start_bar

echo "== the tab"
expect "the tab says the brightness in words" "$(tab_text brightness)" "button: Brightness, 50%"; expect "'brightness get' prints both the screen's and the keyboard's level" "$(ostrobar brightness get)" "screen 50% · keyboard 33%"
move_cursor 25 17; scroll_wheel 1; expect "the wheel up makes the screen 5 % brighter" "$(screen_percent)" 55; scroll_wheel -1; scroll_wheel -1; expect "the wheel down makes the screen 5 % darker each step" "$(screen_percent)" 45; move_cursor 600 600; sleep 0.8
echo 3840 >"$SCREEN_DIR/brightness"; expect "changed by something else" "$(wait_until "ostrobar brightness get" "screen 20% · keyboard 33%")" "screen 20% · keyboard 33%"
ostrobar brightness keyboardUp; sleep 0.4; screenshot Virtual-1 brightness-key; expect "a key for the keyboard's light" "$(keyboard_level)" 2; expect "nothing on the screen: the bar's seen" "$(indicator_count)" 0
ostrobar brightness set 3; ostrobar brightness down; sleep 0.4; expect "by 1 at the bottom" "$(screen_percent)" 2; ostrobar brightness set 0; sleep 0.4; expect "never to black" "$(screen_percent)" 1
ostrobar brightness set 50; ostrobar brightness set much >/dev/null 2>&1; sleep 0.4; expect "nonsense changes nothing" "$(screen_percent)" 50

echo "== the card"
click 25 17; sleep 0.8; screenshot Virtual-1 brightness-card; move_focus_to "slider: Screen" $TAB >/dev/null; expect "the keyboard reaches the screen's slider" "$(focused)" "slider: Screen"
press_key $RIGHT; expect "→ on the screen's slider makes the screen 5 % brighter" "$(screen_percent)" 55; move_focus_to "slider: Keyboard" $TAB >/dev/null; press_key $LEFT; expect "the keyboard's, by its own steps" "$(keyboard_level)" 1; press_key $ESC; move_cursor 600 600; sleep 0.8

echo "== from another pill"
receipt=$(ostrobar giver send brightness.screen brightness 30); sleep 0.8; expect "a brightness sent by another pill is set" "$(screen_percent)" 30
stop_bar; start_bar; sleep 0.5; expect "what it was is kept" "$(cat "$(find "$TEST_DIR/state" -name brightness.json)" | grep -c 55)" 1; record_focus
ostrobar giver withdraw brightness.screen "${receipt% *}" >/dev/null; sleep 0.8; expect "taken back: as it was" "$(screen_percent)" 55
receipt=$(ostrobar giver send brightness.screen brightness 30); sleep 0.8; configure_brightness "{ \"from\": \"$(date -d '-1 hour' +%H:%M)\", \"to\": \"$(date -d '+1 hour' +%H:%M)\", \"set\": { \"brightness\": 80 } }"; expect "an automation too, after it" "$(wait_until screen_percent 80)" 80
ostrobar giver withdraw brightness.screen "${receipt% *}" >/dev/null; sleep 0.8; expect "the first taken back: the automation still holds" "$(screen_percent)" 80; configure_brightness; expect "both taken back: as it was" "$(wait_until screen_percent 55)" 55

echo "== under a fullscreen window"
kitty --title Full >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "fullscreen" })' >/dev/null; sleep 0.8
ostrobar brightness up; expect "the level shows" "$(wait_until indicator_count 1)" 1; sleep 0.3; screenshot Virtual-1 brightness-indicator; expect "the level on the screen goes after a moment" "$(wait_until indicator_count 0)" 0; pkill -x kitty; sleep 0.8

echo "== none"
rm -r "${SCREEN_DIR:?}" "${KEYBOARD_DIR:?}"; expect "without any light the pill leaves the bar" "$(wait_until 'is_on_bar brightness' 0)" 0; expect "and says so" "$(ostrobar brightness up 2>&1 | head -1)" "ostrobar: no light"
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
