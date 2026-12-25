# bash tests/vm/narrow.sh: a bar with too little room: what gives way, the second row, scrolling; and a side bar's fold-out.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; remove_screen W; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,giver} "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/messages RECORDINGS=$REPO/recordings/trial; : >"$MESSAGE_LOG"
example_entry() { echo "{ \"example\": { \"text\": \"$1\" ${2:+, $2} } }"; }
bar_rows="\"left\": [\"giver\", { \"first\": [$(example_entry 'A rather long title'), $(example_entry Cava '"hideFirst": true')] }, { \"second\": [$(example_entry 'Another one here')] }],
 \"center\": [{ \"lists\": [{ \"recorded\": { \"play\": \"list\" } }, { \"recorded\": { \"play\": \"drawing\" } }] }, { \"mid\": [$(example_entry 'In the middle')], \"anchor\": true }],
 \"right\": [{ \"third\": [$(example_entry 'Third from the end')] }, \"simple\", { \"last\": [$(example_entry End)] }]"
configure_narrow_bar() { write_config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"left\", \"monitors\": { \"Virtual-1\": false }, \"bar\": { $bar_rows }, \"giveWay\": [\"shrink first\", \"shrink third\", \"move second\"] ${1:+, $1} }"; sleep 1.6; }
set_screen_width() { timeout 5 hyprctl eval "hl.monitor({output=\"W\", mode=\"$1x800@60\", position=\"4000x0\", scale=1})" >/dev/null; sleep 1.6; }
query_tabs() { timeout 5 "$BIN" bar pills | python3 -c "
import json, sys
tabs = sorted((tab for tab in json.load(sys.stdin) if tab['screen'] == 'W'), key=lambda tab: (tab['y'] > 20, tab['x']))
$1"; }
WIDTHS_CODE='print(" ".join(tab["pill"] + ":" + str(round(tab["width"])) for tab in tabs))'
ROW_COUNTS_CODE='print(sum(1 for tab in tabs if tab["y"] < 20), sum(1 for tab in tabs if tab["y"] > 20))'
FITS_CODE='print(tabs[0]["x"] >= 0 and all(left["x"] + left["width"] <= right["x"] + 0.5 for left, right in zip(tabs, tabs[1:]) if left["y"] == right["y"]) and max(tab["x"] + tab["width"] for tab in tabs) <= '

add_screen W 2000x800@60 4000x0; configure_narrow_bar; start_bar; sleep 1; set_screen_width 2000; move_cursor 5000 600
echo "== less and less room"; echo "     $(query_tabs "$WIDTHS_CODE")"
expect "room for all" "$(query_tabs "$ROW_COUNTS_CODE")" "10 0"; screenshot W 2000
for screen_width in 1300 1150 1000 850 700 560 420; do set_screen_width $screen_width; screenshot W $screen_width; expect "$screen_width: nothing on top of anything, nor outside" "$(query_tabs "$FITS_CODE $screen_width)")" True; echo "     $(query_tabs "$WIDTHS_CODE")"; done
set_screen_width 2000; expect "and all back" "$(query_tabs "$ROW_COUNTS_CODE")" "10 0"; screenshot W back; expect "as it was" "$(for picture in 2000 back; do magick "$SCREENSHOT_DIR/$picture.png" -crop 2000x40+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1

echo "== the second row"
set_screen_width 420; more_x=$(tab_center_x more); move_cursor $((4000 + more_x)) 17; sleep 0.4; screenshot W more; expect "the pointer on ⋯ opens it" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print ($2 > 1)}')" 1
move_cursor $((4000 + more_x)) 50; sleep 0.8; expect "it stays with the pointer in it" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print ($2 > 1)}')" 1; move_cursor 4300 600; sleep 0.8; expect "and closes after it" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print $2}')" 0
click $((4000 + more_x)) 17; move_cursor 4300 600; sleep 0.8; expect "a click keeps it open" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print ($2 > 1)}')" 1
read -r pill_x pill_y < <(query_tabs "tab = [tab for tab in tabs if tab['pill'] == 'recorded' or tab['pill'] == 'simple'][-1]; print(round(tab['x'] + tab['width'] / 2), round(tab['y'] + tab['height'] / 2))"); : >"$MESSAGE_LOG"; click $((4000 + pill_x)) $pill_y; sleep 0.7; screenshot W more-card; expect "a card opens from there" "$(query_tabs 'print([tab["open"] for tab in tabs if tab["open"]])')" "['full']"
ydotool key 1:1 1:0; sleep 0.4; click $((4000 + more_x)) 17; move_cursor 4300 600; sleep 0.8; expect "and a click closes it" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print $2}')" 0
"$BIN" bar toggleKeyboard; sleep 0.5; screenshot W nav; expect "with the keyboard it's open" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print ($2 > 1)}')" 1; for _ in $(seq 8); do ydotool key 106:1 106:0; sleep 0.1; done; sleep 0.3; screenshot W nav-below; ydotool key 1:1 1:0; sleep 0.6; expect "and closed after" "$(query_tabs "$ROW_COUNTS_CODE" | awk '{print $2}')" 0

echo "== scrolling instead"
configure_narrow_bar '"overflow": "scroll"'; set_screen_width 700; screenshot W scroll-0; expect "no second row" "$(query_tabs "$ROW_COUNTS_CODE")" "9 0"; giver_before=$(tab_center_x giver)
move_cursor 4300 17; for _ in 1 2 3; do ydotool mousemove -w -x 0 -y -1; sleep 0.1; done; sleep 0.4; screenshot W scroll-1; giver_after=$(tab_center_x giver); expect "the wheel goes along it ($giver_before → $giver_after)" "$((giver_after != giver_before))" 1
for _ in $(seq 30); do ydotool mousemove -w -x 0 -y -1; done; sleep 0.4; screenshot W scroll-2; expect "to its end, not past it" "$(query_tabs 'print(692 <= max(tab["x"] + tab["width"] for tab in tabs) <= 700 or 0 <= tabs[0]["x"] <= 12)')" True
"$BIN" bar toggleKeyboard; sleep 0.4; ydotool key 105:1 105:0; sleep 0.5; screenshot W scroll-nav; expect "the keyboard brings its pill into sight" "$(query_tabs 'print(tabs[-1]["x"] + tabs[-1]["width"] <= 700)')" True; ydotool key 1:1 1:0

echo "== yielding"
write_config <<<"{ \"monitors\": { \"Virtual-1\": false }, \"bar\": { \"left\": [\"giver\", { \"example\": { \"text\": \"Title\", \"hiddenByCards\": true } }, \"simple\"] } }"; set_screen_width 1280; expect "all three pills are on the bar while no card is open" "$(query_tabs "$ROW_COUNTS_CODE")" "3 0"; "$BIN" giver open >/dev/null; sleep 0.5; expect "aside while another's pinned" "$(query_tabs "$ROW_COUNTS_CODE")" "2 0"; "$BIN" giver close >/dev/null; sleep 0.5; expect "the pill with hiddenByCards is back when the other pill's card closes" "$(query_tabs "$ROW_COUNTS_CODE")" "3 0"

echo "== folded out beside the bar"
# Prints how wide that is that differs between the pictures EDGE-closed and EDGE-nav, in HEIGHT rows from TOP.
changed_width() { magick "$SCREENSHOT_DIR/$1-closed.png" "$SCREENSHOT_DIR/$1-nav.png" -compose difference -composite -threshold 4% -crop "1280x$3+0+$2" +repage -trim -format '%w' info:; }
for edge in left right; do
    write_config <<<"{ \"keyboardPeek\": true, \"keyboardStart\": \"left\", \"monitors\": { \"Virtual-1\": false }, \"bar\": { \"side\": { \"$edge\": { \"top\": [$(example_entry 'Folded out'), { \"recorded\": { \"play\": \"list\" } }], \"bottom\": [\"simple\"] } } } }"; sleep 2; : >"$MESSAGE_LOG"
    read -r tab_x tab_y < <(query_tabs "tab = [tab for tab in tabs if tab['pill'] == 'recorded'][0]; print(round(tab['x'] + tab['width'] / 2), round(tab['y'] + tab['height'] / 2))"); card_offset=$([ $edge = left ] && echo 45 || echo -45)
    move_cursor 4600 600; screenshot W "$edge-closed"; move_cursor $((4000 + tab_x)) $tab_y; sleep 0.7; screenshot W "$edge-fold"; expect "$edge: on the tab it folds out, no card yet" "$(grep -c opened "$MESSAGE_LOG")" 0
    move_cursor $((4000 + tab_x + card_offset)) $tab_y; sleep 0.7; screenshot W "$edge-peek"; expect "past it the card opens" "$(grep -c 'opened.*"peek"\|"peek".*opened' "$MESSAGE_LOG")" 1; move_cursor 4600 600; sleep 0.9
    move_cursor $((4000 + tab_x)) $tab_y; sleep 0.3; click $((4000 + tab_x + card_offset / 2)) $tab_y; sleep 0.6; expect "a click on it pins" "$(grep -c '"full"' "$MESSAGE_LOG")" 1; ydotool key 1:1 1:0; move_cursor 4600 600; sleep 0.6
    "$BIN" bar toggleKeyboard; sleep 0.5; screenshot W "$edge-nav"; read -r unfolded_y unfolded_height < <(query_tabs "tab = [tab for tab in tabs if tab['pill'] == 'example'][0]; print(round(tab['y']), round(tab['height']))"); expect "$edge: the text stays inside the frame" "$(changed_width "$edge" "$unfolded_y" "$unfolded_height")" "$(changed_width "$edge" $((unfolded_y + 8)) 2)"; ydotool key 1:1 1:0; sleep 0.4; screenshot W "$edge-after"; expect "and it's gone after" "$(for picture in "$edge-closed" "$edge-after"; do magick "$SCREENSHOT_DIR/$picture.png" -crop 1280x300+0+0 +repage rgb:- | md5sum; done | sort -u | wc -l)" 1
done
finish
