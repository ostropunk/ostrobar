# bash tests/vm/musicClient.sh: the button to the music client (a terminal here), on two screens.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; noscreen BIG; pkill -f "^kitty --title Made-up"; rm -rf "${T:?}"' EXIT
# soon COMMAND WANTED: runs COMMAND until it prints WANTED, for up to 6 s, and prints what it said last
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
over() { timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(",".join(m["name"] for m in json.load(sys.stdin) if m["specialWorkspace"]["name"] == "special:tunes"))'; }
clients() { timeout 5 hyprctl -j clients | grep -c '"title": "Made-up'; }
at() { o bar pills | python3 -c 'import json, sys
t = [p for p in json.load(sys.stdin) if p["pill"] == "musicClient" and p["screen"] == sys.argv[1]][0]
print(round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2))' "$1"; }
# The tab as it is drawn on a screen
look() { grim -o "$1" "$T/look.png" && read -r x y <<<"$(at "$1")" && magick "$T/look.png" -crop 38x24+$((x - 19))+$((y - 12)) +repage rgb:- | md5sum | cut -c1-8; }
config <<<'{ "bar": { "left": [{ "musicClient": { "workspace": "tunes", "command": "kitty --title \"Made-up music\"" } }] } }'
screen BIG 1920x1080@60 1280x0; begin
till() { for _ in $(seq 60); do eval "$1" && return; sleep 0.1; done; echo "never: $1"; }
till '[ "$(o bar pills | grep -o musicClient\",\"instance | wc -l)" = 2 ]'
# The first screen has moved to make room for the second.
read -r x y <<<"$(at Virtual-1)"; ASIDE=$(timeout 5 hyprctl -j monitors | python3 -c 'import json, sys; print(next(m["x"] for m in json.load(sys.stdin) if m["name"] == "Virtual-1"))')
X="$((ASIDE + x)) $y"; AWAY="$((ASIDE + 600)) 600"; point $AWAY; PLAIN=$(look Virtual-1)
click $X; ok "started by the first click" "$(soon clients 1)" 1; ok "and shown" "$(soon over Virtual-1)" Virtual-1
point $AWAY; ok "with a background there" "$([ "$(look Virtual-1)" != "$PLAIN" ] && echo yes)" yes
ok "and not on the other screen" "$(look BIG)" "$PLAIN"; shot Virtual-1 musicClient
click $X; ok "hidden by the next" "$(soon over '')" ""; point $AWAY; ok "without it again" "$(soon 'look Virtual-1' "$PLAIN")" "$PLAIN"
click $X; ok "shown again" "$(soon over Virtual-1)" Virtual-1; ok "still only one" "$(clients)" 1
pkill -f '^kitty --title Made-up'; ok "closed" "$(soon clients 0)" 0
listen; o bar navTo musicClient >/dev/null; ok "in words" "$(soon on "button: Music player")" "button: Music player"
key $ENTER; ok "started with the keyboard" "$(soon clients 1)" 1
grep -a 'WARN\|ERROR\|panicked\|CRITICAL\|didn.t do' "$LOG" | head -5; echo "$BAD failed"
