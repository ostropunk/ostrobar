# bash tests/vm/modes.sh: another bar while a window's there, by a key and by a command, and the notifications meanwhile.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS $APP 2>/dev/null; pkill -x kitty; rm -rf "${T:?}"' EXIT
do_() { timeout 5 hyprctl dispatch "$1" >/dev/null; sleep 0.3; }
opens() { timeout 5 hyprctl eval "hl.exec_cmd(\"$1 kitty --class $2 --title $2\", { workspace = \"$3\" })" >/dev/null; }
there() { timeout 5 hyprctl clients -j | grep -c "\"class\": \"$1\""; }
names() { o bar pills | grep -o '"pill":"[a-zA-Z]*"' | cut -d'"' -f4 | paste -sd' '; }
level() { timeout 5 hyprctl layers -j | python3 -c 'import json, sys
print(*{n for s in json.load(sys.stdin).values() for n, l in s["levels"].items() for one in l if one["namespace"] == "ostrobar-rs"})'; }
active() { timeout 5 hyprctl activewindow -j | python3 -c 'import json, sys; print(json.load(sys.stdin).get("class"))'; }
# soon WHAT IS: within 5 s
soon() { for _ in $(seq 50); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
send() { for one in "$@"; do echo "$one" >>"$T/app.more"; done; sleep 0.6; }
bell() { o bar navTo notification >/dev/null; sleep 0.4; on; key $ESC; }
pops() { timeout 5 hyprctl layers | grep -c 'namespace: ostrobar-rs-popups'; }
: >"$T/app.more"
config <<'C'
{ "bar": { "left": ["workspaces"], "right": ["notification", "clock"] }, "monitors": { "Virtual-1": { "left": ["clock"], "right": ["notification"] } },
  "modes": {
    "game": { "when": { "apps": ["^game_", "("], "steam": true, "background": true }, "bar": { "right": ["notification"] }, "overlay": true,
              "open": "kitty --class game_started", "notifications": { "popups": [], "bell": ["nobody"], "critical": true } },
    "film": { "when": { "apps": ["^film$"] }, "bar": { "center": ["clock"] } },
    "bare": { "bar": false } } }
C
do_ 'hl.dsp.focus({ workspace = "1" })'; listen; begin
python3 "$REPO/tests/vm/noteapp.py" "$T/app.more" >"$T/app" 2>&1 & APP=$!
sleep 2

echo "== the windows decide"
ok "none" "$(o mode get): $(names)" "none: clock notification"
opens "" film "3 silent"; soon 'there film' 1 >/dev/null; sleep 0.5; ok "one on no screen: still none" "$(o mode get)" none
do_ 'hl.dsp.focus({ workspace = "3" })'; ok "on a screen: its own rows, whatever the screen has" "$(soon 'o mode get' film): $(names)" "film: clock"; shot Virtual-1 modes-film
opens "" game_one "4 silent"; ok "the first in the config, anywhere" "$(soon 'o mode get' game): $(names)" "game: notification"; ok "over fullscreen windows" "$(level)" 3

echo "== the notifications meanwhile"
send '{"title": "Anna", "body": "Lunch?"}' '{"title": "Bo"}'; ok "nothing pops up" "$(pops)" 0; ok "they wait" "$(bell)" "button: Notifications, 0, 2 notifications held until the mode ends"; shot Virtual-1 modes-held
send '{"title": "Fire", "hints": {"urgency": 2}}'; ok "but one that's critical" "$(pops)" 1
announced >/dev/null; pkill -f '[c]lass game_one'; ok "over: back to the next" "$(soon 'o mode get' film)" film; sleep 0.5; ok "under them again" "$(level)" 2
do_ 'hl.dsp.focus({ workspace = "1" })'; ok "none" "$(soon 'o mode get' none): $(names)" "none: clock notification"; sleep 0.5; shot Virtual-1 modes-back; ok "they're in the list" "$(bell)" "button: Notifications, 3"

echo "== more than there's room for"
opens "" game_two "4 silent"; soon 'o mode get' game >/dev/null; for i in 1 2 3 4 5 6; do send "{\"title\": \"Number $i\"}"; done
pkill -f '[c]lass game_two'; ok "they pop up" "$(soon 'o mode get' none) $(soon pops 1)" "none 1"; sleep 0.5; shot Virtual-1 modes-more; ok "all are in the list" "$(bell)" "button: Notifications, 9"

echo "== a game from Steam"
opens "env SteamGameId=1" native "4 silent"; ok "whatever it's called" "$(soon 'o mode get' game)" game; pkill -f '[c]lass native'; ok "gone" "$(soon 'o mode get' none)" none

echo "== by its key"
ok "started" "$(o mode toggle)" none; ok "on, once its window is there" "$(soon 'o mode get' game)" game; ok "gone to" "$(soon active game_started)" game_started
ok "off, whatever the windows" "$(o mode toggle game): $(soon names "clock notification")" "none (by hand): clock notification"
do_ 'hl.dsp.focus({ workspace = "1" })'; ok "on again" "$(o mode toggle game)" game; ok "to its window" "$(soon active game_started)" game_started
o mode toggle game >/dev/null; pkill -f '[c]lass game_started'; ok "once they're gone the windows decide again" "$(soon 'o mode get' none)" none

echo "== by hand"
ok "no bar" "$(o mode set bare): $(soon layers 0)" "bare (by hand): 0"; ok "and back" "$(o mode set auto): $(soon names 'clock notification')" "none: clock notification"
ok "one that isn't there" "$(o mode set nope)" 'ostrobar-rs: no mode "nope" (game, film, bare)'
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
