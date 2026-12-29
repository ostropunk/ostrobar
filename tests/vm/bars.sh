# bash tests/vm/bars.sh: the bars on every edge and screen, the files followed, and a pill's program from start to end.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
at_end 'remove_screen BIG'
use_example_providers; printf '#!/bin/sh\nexit 2\n' >"$TEST_DIR/bin/checkupdates"; printf '#!/bin/sh\nexit 1\n' >"$TEST_DIR/bin/yay"; chmod +x "$TEST_DIR"/bin/*   # no updates
bar_rows='"left": ["workspaces", "submap", { "music": ["musicClient", "cava", "music"] }, "windowTitle"],
 "center": ["launcher", "atlas", "capture", { "clock": ["example", "clock"], "anchor": true }, { "messages": ["signal", "phone", "mail", "notification"] }],
 "right": [{ "departures": { "provider": "exampleDepartures" } }, { "weather": { "provider": "exampleWeather" } }, "system", { "connections": ["sound", "bluetooth", "network"] }, "tray", { "session": ["settings", "updates", "power"] }]'
add_screen BIG 2560x1440@60 1280x0

echo "== one pill, two screens"
write_config <<<"{ \"language\": \"sv\", \"bar\": { $bar_rows } }"
start_bar; EXAMPLE_PID=$(example_pid); expect "the example pill runs" "$(kill -0 $EXAMPLE_PID && echo yes)" yes
expect "a window per screen" "$(layer_count)" 2
expect "one program for both" "$(example_count)" 1
expect "nothing to warn about" "$(grep '^warn' "$BAR_LOG")" ""
screenshot BIG top; screenshot Virtual-1 small

echo "== clicks come back on every screen"
write_config <<<'{ "language": "sv", "bar": { "left": ["example"] } }'; sleep 1.5
expect "the same program after the config changed" "$(example_pid)" "$EXAMPLE_PID"
screenshot BIG click-0; click 1340 17; click 1340 17; click 1340 17 0xC1
move_cursor 2000 700; screenshot BIG click-3; screenshot Virtual-1 click-3-small
expect "both screens show it alike" "$(for picture in click-3 click-3-small; do magick "$SCREENSHOT_DIR/$picture.png" -crop 200x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
expect "and it changed" "$(for picture in click-0 click-3; do magick "$SCREENSHOT_DIR/$picture.png" -crop 200x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 2

echo "== the files are followed"
write_config <<<'{ "theme": "gruvbox/light", "language": "en", "bar": { "left": [{ "example": { "text": "Hello" } }, { "example": { "text": "Again" } }] } }'; sleep 1.5; screenshot BIG light
write_config <<<'{ "theme": "gruvbox/light" "bar": {} }'; sleep 1.5; screenshot BIG broken
expect "a broken config changes none of the pills" "$(for picture in light broken; do magick "$SCREENSHOT_DIR/$picture.png" -crop 1280x34+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
expect "but a warning comes" "$(for picture in light broken; do magick "$SCREENSHOT_DIR/$picture.png" -crop 60x34+2500+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 2
expect "and is said, with its line" "$(grep -c "^warn: .*can't be read (there may be a comma missing at the end of line 1)" "$BAR_LOG")" 1
expect "still the same program" "$(example_pid)" "$EXAMPLE_PID"
expect "the last that worked is kept" "$(grep -c Again "$TEST_DIR/state/ostrobar/config.last-good.json")" 1
ln -sf "$TEST_DIR/elsewhere.json" "$CONFIG.link"; echo '{ "bar": { "left": ["clock"] } }' >"$TEST_DIR/elsewhere.json"; mv "$CONFIG.link" "$CONFIG"; sleep 1.5
expect "a pill taken off the bar ends" "$(example_count)" 0
echo '{ "bar": { "left": ["example"] } }' >"$TEST_DIR/elsewhere.json"; sleep 1.5
expect "a config that's a link is followed too" "$(example_count)" 1
rm "$CONFIG"

echo "== every edge"
for bar_width in compact wide; do
    write_config <<<"{ \"language\": \"sv\", \"barWidth\": \"$bar_width\", \"bar\": { \"bottom\": { $bar_rows }, \"side\": {
      \"left\": { \"width\": \"$bar_width\", \"top\": [{ \"example\": { \"text\": \"21:34\" } }, \"workspaces\"], \"middle\": [{ \"example\": { \"text\": \"2026-12-16\" } }], \"bottom\": [{ \"a\": [{ \"weather\": { \"provider\": \"exampleWeather\" } }, \"mail\"] }] },
      \"right\": { \"width\": \"$bar_width\", \"top\": [{ \"example\": { \"text\": \"Hello\", \"sideText\": false } }], \"middle\": [{ \"b\": [\"clock\", \"example\"] }], \"bottom\": [\"power\"] } } },
      \"monitors\": { \"Virtual-1\": false } }"; sleep 1.8
    screenshot BIG "edges-$bar_width"; expect "three bars, and none on the other screen ($bar_width)" "$(layer_count)" 3
done

write_config <<<"{ \"bar\": { \"side\": { \"left\": { \"width\": \"wide\", \"top\": [\"example\"] } } } }"; sleep 1.5; WIDE_WIDTH=$(side_bar_width)
write_config <<<"{ \"bar\": { \"side\": { \"left\": { \"width\": \"compact\", \"top\": [\"example\"] } } } }"; sleep 1.5; COMPACT_WIDTH=$(side_bar_width)
expect "wide and then compact: thinner again ($WIDE_WIDTH, $COMPACT_WIDTH)" "$((COMPACT_WIDTH < WIDE_WIDTH))" 1

echo "== text and icons in the middle of their box"
mkdir -p "$TEST_DIR/config/ostrobar/themes/sized"
for font_size in 12 13 14 15 16 17; do
    echo "{ \"inherits\": \"everforest/dark\", \"font\": { \"size\": $font_size } }" >"$TEST_DIR/config/ostrobar/themes/sized/$font_size.json"
    write_config <<<"{ \"theme\": \"sized/$font_size\", \"bar\": { \"left\": [{ \"example\": { \"text\": \"HEH\" } }] } }"; sleep 1.5; screenshot BIG "level-$font_size"
    expect "at $font_size px, at most half a pixel off" "$(python3 "$REPO/tests/vm/check_tab_alignment.py" "$SCREENSHOT_DIR/level-$font_size.png")" "icon ok, text ok"
done

expect "each size its own picture" "$(md5sum "$SCREENSHOT_DIR"/level-*.png | cut -c1-32 | sort -u | wc -l)" 6
echo '{ "inherits": "gruvbox/light" }' >"$TEST_DIR/config/ostrobar/themes/sized/17.json"; sleep 1.5; screenshot BIG followed
expect "the theme's own file is followed" "$(cmp -s "$SCREENSHOT_DIR/followed.png" "$SCREENSHOT_DIR/level-17.png" || echo changed)" changed

echo "== screens come and go"
write_config <<<'{ "bar": { "left": ["example"] } }'; sleep 1.5; expect "the bar is on both screens" "$(layer_count)" 2
remove_screen BIG; sleep 1; expect "a screen that's removed takes its bar with it" "$(layer_count)" 1; expect "the bar goes on" "$(kill -0 $BAR_PID && echo yes)" yes
add_screen BIG 2560x1440@60 1280x0 1.5; sleep 1; expect "back, at another scale" "$(layer_count)" 2; screenshot BIG scaled

echo "== the end"
"$BIN" >"$TEST_DIR/second" 2>&1; expect "a second start leaves the first alone" "$(pgrep -xc ostrobar)" 1
awk '/^Pss:/{printf "the bar: PSS %.0f MB, ", $2/1024}' /proc/$BAR_PID/smaps_rollup; awk '/^Pss:/{printf "the pill: %.1f MB\n", $2/1024}' /proc/$(example_pid)/smaps_rollup
ticks_before=$(awk '{print $14+$15}' /proc/$BAR_PID/stat); sleep 5; ticks_after=$(awk '{print $14+$15}' /proc/$BAR_PID/stat); expect "nothing to do, nothing done (CPU over 5 s)" "$((ticks_after - ticks_before))" 0
kill $BAR_PID; sleep 1; expect "closed, its pill ends" "$(pgrep -xc ostrobar) $(example_count)" "0 0"
start_bar; expect "the example pill runs once after the bar is started again" "$(example_count)" 1; kill -ABRT $BAR_PID; sleep 0.5; expect "crashed, its pill ends too" "$(example_count)" 0
expect_soon "and it starts again by itself, with its pill" 'echo "$(layer_count) $(example_count)"' "2 1"; expect "as a new process" "$([ "$(pgrep -x ostrobar)" != $BAR_PID ] && echo yes)" yes
kill_restarter; expect_soon "it ends together with ostrobar-restarter" 'pgrep -xc ostrobar' 0
expect "no real service was asked" "$(cat "$TEST_DIR/requests")" ""
finish 'Your settings can.t be read' 'the bar ended \(signal: 6'
