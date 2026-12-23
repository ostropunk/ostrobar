# bash tests/vm/brightness.sh: the screen's and the keyboard's light, with made-up lights and a stand-in for busctl.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; pkill -x kitty; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
C=$T/sys/class; S=$C/backlight/intel_backlight K=$C/leds/x::kbd_backlight; export OSTROBAR_SYS=$T/sys
mkdir -p "$T/bin" "$S" "$K" "$T/config/ostrobar/pills"; cp -r "$REPO/tests/vm/giver" "$T/config/ostrobar/pills/"
echo 19200 >"$S/max_brightness"; echo 9600 >"$S/brightness"; echo 3 >"$K/max_brightness"; echo 1 >"$K/brightness"
cat >"$T/bin/busctl" <<B
#!/bin/sh
# … call org.freedesktop.login1 SESSION INTERFACE SetBrightness ssu CLASS NAME LEVEL
case "\$*" in *" SetBrightness ssu "*) shift \$((\$# - 3)); echo "\$3" >"$C/\$1/\$2/brightness" ;; *) exec $(command -v busctl) "\$@" ;; esac
B
chmod +x "$T/bin/busctl"; export PATH=$T/bin:$PATH
screen() { echo $(($(cat "$S/brightness") / 192)); }
keyboard() { cat "$K/brightness"; }
wheel() { timeout 5 ydotool mousemove --wheel -x 0 -y $1 >/dev/null; sleep 0.6; }
shows() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-indicator'; }
says() { o bar navTo brightness >/dev/null; sleep 0.6; on; key $ESC; }
there() { o bar pills | grep -c '"pill":"brightness"'; }
# soon WHAT IS: waits for a value for up to 8 s
soon() { for _ in $(seq 80); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
# conf [AUTOMATION]: writes a config
conf() { config <<<"{ \"bar\": { \"left\": [\"brightness\", \"giver\"] }, \"hoverPeek\": true, \"extras\": { \"brightness.screen\": true }, \"automations\": [${1:-}] }"; }
conf
listen; begin

echo "== the tab"
ok "in words" "$(says)" "button: Brightness, 50%"; ok "from outside" "$(o brightness get)" "screen 50% · keyboard 33%"
point 25 17; wheel 1; ok "the wheel" "$(screen)" 55; wheel -1; wheel -1; ok "and down" "$(screen)" 45; point 600 600; sleep 0.8
echo 3840 >"$S/brightness"; ok "changed by something else" "$(soon "o brightness get" "screen 20% · keyboard 33%")" "screen 20% · keyboard 33%"
o brightness keyboardUp; sleep 0.4; shot Virtual-1 brightness-key; ok "a key for the keyboard's light" "$(keyboard)" 2; ok "nothing on the screen: the bar's seen" "$(shows)" 0
o brightness set 3; o brightness down; sleep 0.4; ok "by 1 at the bottom" "$(screen)" 2; o brightness set 0; sleep 0.4; ok "never to black" "$(screen)" 1
o brightness set 50; o brightness set much >/dev/null 2>&1; sleep 0.4; ok "nonsense changes nothing" "$(screen)" 50

echo "== the card"
click 25 17; sleep 0.8; shot Virtual-1 brightness-card; reach "slider: Screen" $TAB >/dev/null; ok "the screen" "$(on)" "slider: Screen"
key $RIGHT; ok "→" "$(screen)" 55; reach "slider: Keyboard" $TAB >/dev/null; key $LEFT; ok "the keyboard's, by its own steps" "$(keyboard)" 1; key $ESC; point 600 600; sleep 0.8

echo "== from another pill"
sent=$(o giver send brightness.screen brightness 30); sleep 0.8; ok "it's set" "$(screen)" 30
end; begin; sleep 0.5; ok "what it was is kept" "$(cat "$(find "$T/state" -name brightness.json)" | grep -c 55)" 1; listen
o giver withdraw brightness.screen "${sent% *}" >/dev/null; sleep 0.8; ok "taken back: as it was" "$(screen)" 55
sent=$(o giver send brightness.screen brightness 30); sleep 0.8; conf "{ \"from\": \"$(date -d '-1 hour' +%H:%M)\", \"to\": \"$(date -d '+1 hour' +%H:%M)\", \"set\": { \"brightness\": 80 } }"; ok "an automation too, after it" "$(soon screen 80)" 80
o giver withdraw brightness.screen "${sent% *}" >/dev/null; sleep 0.8; ok "the first taken back: the automation still holds" "$(screen)" 80; conf; ok "both taken back: as it was" "$(soon screen 55)" 55

echo "== under a fullscreen window"
kitty --title Full >/dev/null 2>&1 & sleep 1.5
timeout 5 hyprctl dispatch 'hl.dsp.window.fullscreen({ mode = "fullscreen" })' >/dev/null; sleep 0.8
o brightness up; ok "the level shows" "$(soon shows 1)" 1; sleep 0.3; shot Virtual-1 brightness-indicator; ok "and goes" "$(soon shows 0)" 0; pkill -x kitty; sleep 0.8

echo "== none"
rm -r "${S:?}" "${K:?}"; ok "it goes" "$(soon there 0)" 0; ok "and says so" "$(o brightness up 2>&1 | head -1)" "ostrobar: no light"
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
