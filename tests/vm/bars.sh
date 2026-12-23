# bash tests/vm/bars.sh: the bars on every edge and screen, the files followed, and a pill's program from start to end.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; noscreen BIG; rm -rf "${T:?}"' EXIT
rows='"left": ["workspaces", "submap", { "music": ["musicClient", "cava", "music"] }, "windowTitle"],
 "center": ["launcher", "atlas", "capture", { "clock": ["example", "clock"], "anchor": true }, { "messages": ["signal", "phone", "mail", "notification"] }],
 "right": ["departures", "weather", "system", { "connections": ["sound", "bluetooth", "network"] }, "tray", { "session": ["settings", "updates", "power"] }]'
screen BIG 2560x1440@60 1280x0

echo "== one pill, two screens"
config <<<"{ \"language\": \"sv\", \"bar\": { $rows } }"
begin; PILL=$(pill); ok "it runs" "$(kill -0 $PILL && echo yes)" yes
ok "a window per screen" "$(layers)" 2
ok "one program for both" "$(pills)" 1
ok "nothing to warn about" "$(grep '^warn' "$LOG")" ""
shot BIG top; shot Virtual-1 small

echo "== clicks come back on every screen"
config <<<'{ "language": "sv", "bar": { "left": ["example"] } }'; sleep 1.5
ok "the same program after the config changed" "$(pill)" "$PILL"
shot BIG click-0; click 1340 17; click 1340 17; click 1340 17 0xC1
point 2000 700; shot BIG click-3; shot Virtual-1 click-3-small
ok "both screens show it alike" "$(for f in click-3 click-3-small; do magick "$SHOTS/$f.png" -crop 200x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
ok "and it changed" "$(for f in click-0 click-3; do magick "$SHOTS/$f.png" -crop 200x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 2

echo "== the files are followed"
config <<<'{ "theme": "gruvbox/light", "language": "en", "bar": { "left": [{ "example": { "text": "Hello" } }, { "example": { "text": "Again" } }] } }'; sleep 1.5; shot BIG light
config <<<'{ "theme": "gruvbox/light" "bar": {} }'; sleep 1.5; shot BIG broken
ok "a broken config changes none of the pills" "$(for f in light broken; do magick "$SHOTS/$f.png" -crop 1280x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
ok "but a warning comes" "$(for f in light broken; do magick "$SHOTS/$f.png" -crop 60x34+2500+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 2
ok "and is said, with its line" "$(grep -c "can't be read (there may be a comma missing at the end of line 1)" "$LOG")" 1
ok "still the same program" "$(pill)" "$PILL"
ok "the last that worked is kept" "$(grep -c Again "$T/state/ostrobar/config.last-good.json")" 1
ln -sf "$T/elsewhere.json" "$CONFIG.link"; echo '{ "bar": { "left": ["clock"] } }' >"$T/elsewhere.json"; mv "$CONFIG.link" "$CONFIG"; sleep 1.5
ok "a pill taken off the bar ends" "$(pills)" 0
echo '{ "bar": { "left": ["example"] } }' >"$T/elsewhere.json"; sleep 1.5
ok "a config that's a link is followed too" "$(pills)" 1
rm "$CONFIG"

echo "== every edge"
for wide in compact wide; do
    config <<<"{ \"language\": \"sv\", \"barWidth\": \"$wide\", \"bar\": { \"bottom\": { $rows }, \"side\": {
      \"left\": { \"width\": \"$wide\", \"top\": [{ \"example\": { \"text\": \"21:34\" } }, \"workspaces\"], \"middle\": [{ \"example\": { \"text\": \"2026-12-16\" } }], \"bottom\": [{ \"a\": [\"weather\", \"mail\"] }] },
      \"right\": { \"width\": \"$wide\", \"top\": [{ \"example\": { \"text\": \"Hello\", \"sideText\": false } }], \"middle\": [{ \"b\": [\"clock\", \"example\"] }], \"bottom\": [\"power\"] } } },
      \"monitors\": { \"Virtual-1\": false } }"; sleep 1.8
    shot BIG "edges-$wide"; ok "three bars, and none on the other screen ($wide)" "$(layers)" 3
done

config <<<"{ \"bar\": { \"side\": { \"left\": { \"width\": \"wide\", \"top\": [\"example\"] } } } }"; sleep 1.5; W=$(width)
config <<<"{ \"bar\": { \"side\": { \"left\": { \"width\": \"compact\", \"top\": [\"example\"] } } } }"; sleep 1.5; N=$(width)
ok "wide and then compact: thinner again ($W, $N)" "$((N < W))" 1

echo "== text and icons in the middle of their box"
mkdir -p "$T/config/ostrobar/themes/sized"
for size in 12 13 14 15 16 17; do
    echo "{ \"inherits\": \"everforest/dark\", \"font\": { \"size\": $size } }" >"$T/config/ostrobar/themes/sized/$size.json"
    config <<<"{ \"theme\": \"sized/$size\", \"bar\": { \"left\": [{ \"example\": { \"text\": \"HEH\" } }] } }"; sleep 1.5; shot BIG "level-$size"
    ok "at $size px, at most half a pixel off" "$(python3 "$(dirname "$0")/level.py" "$SHOTS/level-$size.png")" "icon ok, text ok"
done

ok "each size its own picture" "$(md5sum "$SHOTS"/level-*.png | cut -c1-32 | sort -u | wc -l)" 6
echo '{ "inherits": "gruvbox/light" }' >"$T/config/ostrobar/themes/sized/17.json"; sleep 1.5; shot BIG followed
ok "the theme's own file is followed" "$(cmp -s "$SHOTS/followed.png" "$SHOTS/level-17.png" || echo changed)" changed

echo "== screens come and go"
config <<<'{ "bar": { "left": ["example"] } }'; sleep 1.5; ok "both" "$(layers)" 2
noscreen BIG; sleep 1; ok "one gone" "$(layers)" 1; ok "the bar goes on" "$(kill -0 $BAR && echo yes)" yes
screen BIG 2560x1440@60 1280x0 1.5; sleep 1; ok "back, at another scale" "$(layers)" 2; shot BIG scaled

echo "== the end"
"$BIN" >"$T/second" 2>&1; ok "a second start leaves the first alone" "$(pgrep -xc ostrobar)" 1
awk '/^Pss:/{printf "the bar: PSS %.0f MB, ", $2/1024}' /proc/$BAR/smaps_rollup; awk '/^Pss:/{printf "the pill: %.1f MB\n", $2/1024}' /proc/$(pill)/smaps_rollup
a=$(awk '{print $14+$15}' /proc/$BAR/stat); sleep 5; b=$(awk '{print $14+$15}' /proc/$BAR/stat); ok "nothing to do, nothing done (CPU over 5 s)" "$((b - a))" 0
kill $BAR; sleep 1; ok "closed, its pill ends" "$(pgrep -xc ostrobar) $(pills)" "0 0"
begin; ok "started again" "$(pills)" 1; kill -9 $BAR; sleep 1; ok "crashed, its pill ends too" "$(pills)" 0
grep -E "^(warn|error)|WARNING|CRITICAL|panick" "$LOG"
echo "$BAD failed"
