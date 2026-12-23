# bash tests/vm/tray.sh: apps with tray icons: their tabs, clicks and menus.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS $APPS 2>/dev/null; rm -rf "${T:?}"' EXIT
APPS=""; app() { : >"$T/$1.more"; python3 "$REPO/tests/vm/trayapp.py" "$1" "$2" "$T/$1.more" >>"$T/$1" 2>"$T/$1.err" & APPS="$APPS $!"; }
did() { sleep 0.5; paste -sd';' "$T/$1"; : >"$T/$1"; }
# soon WHAT IS: waits for a value for up to 5 s
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
tabs() { o bar pills | python3 -c 'import json, sys; print(sum(p["pill"] == "tray" for p in json.load(sys.stdin)))'; }
at() { o bar pills | python3 -c 'import json, sys; all = [p for p in json.load(sys.stdin) if p["pill"] == "tray"]; print(round(all[int(sys.argv[1])]["x"] + all[int(sys.argv[1])]["width"] / 2))' $1; }
config <<<'{ "bar": { "left": ["tray"], "right": ["clock"] }, "hoverPeek": true }'
app early '{"IconName": "kitty"}'; listen; begin

echo "== they come"
ok "one that was there before the bar" "$(soon tabs 1)" 1
app pixels '{"ToolTip": "Pixels, 3 new"}'; ok "one that comes" "$(soon tabs 2)" 2
app only '{"ItemIsMenu": true, "IconName": "no-such-icon", "Status": "Passive"}'; ok "another" "$(soon tabs 3)" 3
app blueman '{}'; app bare '{"Menu": "/NO_DBUSMENU", "IconName": "kitty"}'; ok "not a hidden one" "$(soon tabs 4)" 4; sleep 0.5; ok "still" "$(tabs)" 4; shot Virtual-1 tray

echo "== clicks"
X=$(at 1); point $X 17; sleep 0.8; ok "hovering opens nothing" "$(open)" ""
click $X 17; ok "left" "$(did pixels) $(open)" "activate "; click $X 17 0xC2; ok "middle" "$(did pixels) $(open)" "second "
click $X 17 0xC1; sleep 0.6; ok "right: the menu" "$(did pixels) $(open)" 'opened 0 "open":"full"'; shot Virtual-1 tray-menu
click $X 17 0xC1; ok "right again: closed" "$(did pixels) $(open)" "closed 0 "
click $(at 2) 17; ok "one that only has a menu: left opens it" "$(did only) $(open)" 'opened 0 "open":"full"'; key $ESC; did only >/dev/null
click $(at 3) 17 0xC1; ok "one without: right does nothing" "$(did bare) $(open)" " "

echo "== the menu, with the keyboard"
point 600 600; o bar navTo tray; key $RIGHT; ok "its name is the app's own words" "$(on)" "button: Pixels, 3 new"; key $ENTER; ok "Enter opens it" "$(open) $(on)" '"open":"full" button: Show window'
key $DOWN; ok "past the line" "$(on)" "switch: Mute"; key $SPACE; ok "chosen, and closed" "$(did pixels) $(open)" "opened 0;clicked 3;closed 0 "
key $ENTER; reach More >/dev/null; ok "past the one that can't be used" "$(on)" "button: More"; shot Virtual-1 tray-muted; key $SPACE; ok "a submenu" "$(did pixels)" "opened 0;opened 5"; echo "     the keyboard is on: $(on)"; shot Virtual-1 tray-sub
reach Deep >/dev/null; key $ESC; ok "Esc: back, not closed" "$(did pixels) $(open)" 'closed 5 "open":"full"'; echo "     the keyboard is on: $(on)"
reach More >/dev/null; key $SPACE; reach Deep >/dev/null; key 14; ok "Backspace too" "$(did pixels) $(open)" 'opened 5;closed 5 "open":"full"'
reach More >/dev/null; key $SPACE; reach Deep >/dev/null; key $SPACE; ok "one in it" "$(did pixels) $(open)" "opened 5;clicked 6;closed 0 "; key $ESC
point 600 600; o bar navTo tray; key $RIGHT $RIGHT $RIGHT $ENTER; ok "one without a menu: Enter is its click" "$(did bare) $(open)" "activate "

echo "== they change, and go"
echo '{"IconName": "kitty", "ToolTip": "Other"}' >>"$T/pixels.more"; sleep 0.6; o bar navTo tray; key $RIGHT; ok "another name" "$(on)" "button: Other"; key $ESC; shot Virtual-1 tray-other
ok "its picture is gone" "$(ls "$XDG_RUNTIME_DIR/ostrobar/tray" 2>/dev/null | wc -l)" 1
echo null >>"$T/pixels.more"; ok "one that ends" "$(soon tabs 3)" 3
pkill -x ostrobar-tray; ok "the pill starts again: they're all back" "$(sleep 2; soon tabs 3)" 3

echo "== a light theme"
o theme set gruvbox/light >/dev/null; sleep 1; shot Virtual-1 tray-light
grep -iE 'warn|error|panick|tray' "$LOG" | sort | uniq -c | cut -c1-190 | head; cat "$T"/*.err | head
echo "$BAD failed"
