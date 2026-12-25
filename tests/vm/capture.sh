# bash tests/vm/capture.sh: screenshots, recordings, the replay buffer and streaming. The recorder, the screenshot's tools and the keyring are
# stand-ins; what captures leave out of the bar is looked at for real.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
at_end 'systemctl --user stop ostrobar-{recording,replay,stream} 2>/dev/null; rm -rf "$XDG_RUNTIME_DIR/ostrobar/capture"'
make_stand_in() { printf '#!/bin/sh\n%s\n' "$2" >"$TEST_DIR/bin/$1"; chmod +x "$TEST_DIR/bin/$1"; }
mkdir "$TEST_DIR/bin" "$TEST_DIR/shots" "$TEST_DIR/videos"; export PATH=$TEST_DIR/bin:$PATH; : >"$TEST_DIR/requests"; : >"$TEST_DIR/notifications"; : >"$TEST_DIR/pipewire-objects"; magick -size 320x200 gradient:orange-navy "$TEST_DIR/shot.png"
make_stand_in slurp "echo slurp \$* >>$TEST_DIR/requests; cat >$TEST_DIR/offered-boxes; [ ! -e $TEST_DIR/selection-cancelled ] && echo '10,20 300x200'"
# The pill's pictures are made up. The test's own are real.
REAL_GRIM=$(command -v grim); make_stand_in grim "case \$* in *' -') echo grim \$* >>$TEST_DIR/requests; cat $TEST_DIR/shot.png ;; *) exec $REAL_GRIM \"\$@\" ;; esac"; make_stand_in hyprpicker "echo hyprpicker \$* >>$TEST_DIR/requests; echo \$\$ >$TEST_DIR/still-screen; exec sleep 77"; make_stand_in satty "echo satty \$* >>$TEST_DIR/requests"; make_stand_in xdg-open "echo opened \$* >>$TEST_DIR/requests"; make_stand_in wl-copy "cat >$TEST_DIR/copied; sleep 66 >/dev/null 2>&1 &"
# The button that is used is written to $TEST_DIR/chosen-button
make_stand_in notify-send "echo \$* >>$TEST_DIR/notifications; cat $TEST_DIR/chosen-button 2>/dev/null; rm -f $TEST_DIR/chosen-button"; make_stand_in pw-dump "exec tail -n +1 -f $TEST_DIR/pipewire-objects"
cat >"$TEST_DIR/bin/gpu-screen-recorder" <<R
#!/bin/bash
# Works as the real recorder: a recording is written when it is told to stop, but the replay buffer only when it is asked to
echo "recorder \$*" >>$TEST_DIR/requests; [ -e $TEST_DIR/recorder-fails ] && { echo "gsr error: made to fail"; exit 1; }
for argument in "\$@"; do [ "\$previous" = -o ] && output_path=\$argument; previous=\$argument; done
[ -e $TEST_DIR/recorder-ends-early ] && { rm $TEST_DIR/recorder-ends-early; echo film >"\$output_path/Video_2026-01-01_00-00-00.mp4"; echo 'gsr info: new state: "streaming"'; sleep 3; exit 0; }
trap 'case "\$*" in *" -r "*|*rtmp*) ;; *) echo film >"\$output_path" ;; esac; exit 0' INT
echo 'gsr info: new state: "streaming"'; while :; do sleep 0.1; done
R
cat >"$TEST_DIR/bin/gsr-cli" <<R
#!/bin/sh
echo "cli \$3" >>$TEST_DIR/requests; case \$3 in save-replay) echo film >$TEST_DIR/videos/Replay.mp4; echo $TEST_DIR/videos/Replay.mp4 ;; stop-replay-recording) echo film >$TEST_DIR/videos/Own.mp4; echo $TEST_DIR/videos/Own.mp4 ;; esac
R
cat >"$TEST_DIR/bin/secret-tool" <<R
#!/bin/sh
case \$1 in store) cat >$TEST_DIR/secret ;; lookup) [ -s $TEST_DIR/secret ] && cat $TEST_DIR/secret ;; clear) rm -f $TEST_DIR/secret ;; esac
R
REAL_BUSCTL=$(command -v busctl); cat >"$TEST_DIR/bin/busctl" <<R
#!/bin/sh
case "\$*" in *SearchItems*) [ -s $TEST_DIR/secret ] && echo 'aoao 1 "/one" 0' || echo 'aoao 0 0' ;; *) exec $REAL_BUSCTL "\$@" ;; esac
R
chmod +x "$TEST_DIR"/bin/*
request_count() { grep -c -- "$1" "$TEST_DIR/requests"; }
last_request() { grep "^$1" "$TEST_DIR/requests" | tail -1; }
configure_capture() { write_config <<<"{ \"bar\": { \"left\": [{ \"capture\": { \"shotFolder\": \"$TEST_DIR/shots\", \"videoFolder\": \"$TEST_DIR/videos\"$1 } }, \"clock\"] }, \"hoverPeek\": true, \"theme\": \"gruvbox/light\"$2 }"; }
configure_capture; start_bar; record_focus
open_point() { tab_value capture 'round(tab["x"] + 14), round(tab["y"] + tab["height"] / 2)'; }
# The ■ is last on the tab.
stop_point() { tab_value capture 'round(tab["x"] + tab["width"] - 13), round(tab["y"] + tab["height"] / 2)'; }

echo "== a screenshot"
screenshot Virtual-1 capture-tab; echo edit >"$TEST_DIR/chosen-button"; ostrobar capture screenshot area; expect "an area, on a screen that stands still" "$(wait_until 'request_count "^grim"' 1) $(cut -d' ' -f1- "$TEST_DIR/requests" | grep '^hyprpicker\|^slurp\|^grim' | paste -sd';')" "1 hyprpicker -r -z;slurp -d;grim -g 10,20 300x200 -"; expect "and it moves again" "$(wait_until '[ -s "$TEST_DIR/still-screen" ] && running_count "$(cat "$TEST_DIR/still-screen")"' 0)" 0
expect "saved, copied and told" "$(wait_until 'ls "$TEST_DIR/shots" | wc -l' 1) $(wait_until 'cmp "$TEST_DIR/copied" "$TEST_DIR/shot.png" && echo same' same) $(wait_until 'grep -c "The screenshot is saved" "$TEST_DIR/notifications"' 1)" "1 same 1"; expect "the button in the notification opens the screenshot in satty" "$(wait_until 'request_count "^satty --filename $TEST_DIR/shots/"' 1)" 1
ostrobar capture screenshot screen; expect "'capture screenshot screen' takes the whole screen" "$(wait_until 'last_request grim' 'grim -o Virtual-1 -')" "grim -o Virtual-1 -"
kitty --class shotme sleep 20 >/dev/null 2>&1 & WINDOW_PID=$!; sleep 2; window_box=$(hyprctl clients -j | python3 -c 'import json, sys; window = next(window for window in json.load(sys.stdin) if window["class"] == "shotme"); print("{},{} {}x{}".format(*window["at"], *window["size"]))')
ostrobar capture screenshot window; expect "'capture screenshot window' lets the user choose among the windows" "$(wait_until 'last_request slurp' 'slurp -r') $(grep -cx -- "$window_box" "$TEST_DIR/offered-boxes")" "slurp -r 1"; kill $WINDOW_PID
sleep 1; COUNT_BEFORE=$(ls "$TEST_DIR/shots" | wc -l); touch "$TEST_DIR/selection-cancelled"; ostrobar capture screenshot area; sleep 1; expect "Esc saves nothing" "$(ls "$TEST_DIR/shots" | wc -l)" "$COUNT_BEFORE"; expect_none "and isn't a failure" "The screenshot couldn't be taken" "$REPO/pills/capture/languages/en.json" "$TEST_DIR/notifications"; rm "$TEST_DIR/selection-cancelled"
expect "'capture screenshot' with an unknown word says which there are" "$(ostrobar capture screenshot all)" "ostrobar: screenshot area|window|screen"
click $(open_point); sleep 0.6; screenshot Virtual-1 capture-card; expect "the last one is in the card" "$(move_focus_to 'Open the last')" "button: Open the last screenshot"; press_key $ESC; move_cursor 900 600

echo "== a recording"
take_announcements >/dev/null; ostrobar capture record; expect "an area, with the desktop's sound" "$(wait_until 'request_count "^recorder"' 1) $(last_request recorder | cut -d' ' -f2-10)" "1 -w region -region 300x200+10+20 -a default_output -f 60 -o"; sleep 0.5; expect "a screen reader is told that the recording has started" "$(take_announcements)" "The recording has started"
sleep 1.5; screenshot Virtual-1 capture-recording; expect "in words, without the time" "$(tab_text capture 0.4 | grep -c 'Recording$')" 1
stop_bar; "$BIN" >>"$BAR_LOG" 2>&1 & BAR_PID=$!; disown; sleep 2.5; record_focus; expect "it goes on over a restart" "$(tab_text capture 0.4 | grep -c 'Recording$')" 1; expect "and what was copied can still be pasted" "$([ "$(pgrep -fc "^sleep 66")" -gt 0 ] && echo yes)" yes; pkill -f "^sleep 66"
click $(open_point); sleep 0.6; screenshot Virtual-1 capture-card-recording; expect "a click on the pill opens the card, and it goes on" "$(tab_text capture 0.4 | grep -c 'Recording$')" 1; press_key $ESC; move_cursor 900 600
click $(stop_point); move_cursor 900 600; expect "its ■ stops it, and it's saved" "$(wait_until 'grep -c "The recording is saved" "$TEST_DIR/notifications"' 1) $(cat "$TEST_DIR"/videos/*.mp4)" "1 film"; expect "the bar is as before" "$(wait_until 'tab_text capture 0.4 | grep -c Recording' 0)" 0
touch "$TEST_DIR/recorder-fails"; ostrobar capture record; expect "one that fails says why" "$(wait_until 'grep -o "The recording failed.*" "$TEST_DIR/notifications"' "The recording failed gsr error: made to fail")" "The recording failed gsr error: made to fail"; rm "$TEST_DIR/recorder-fails"
click $(open_point); sleep 0.5; move_focus_to 'Recording: Area' >/dev/null; press_key $RIGHT; expect "the screen, as a choice" "$(focused)" "toggle button: Recording: Screen"; press_key $SPACE; expect "Record, apart from the choices" "$(move_focus_to 'Record$')" "button: Record"; screenshot Virtual-1 capture-chosen; COUNT_BEFORE=$(request_count '^recorder')
press_key $SPACE; move_cursor 900 600; expect "it records what's chosen" "$(wait_until 'request_count "^recorder"' $((COUNT_BEFORE + 1))) $(last_request recorder | grep -c -- '-w region')" "$((COUNT_BEFORE + 1)) 0"; ostrobar capture stopRecording >/dev/null; expect "the recording of the chosen target is saved, and a notification says so" "$(wait_until 'grep -c "The recording is saved" "$TEST_DIR/notifications"' 2)" 2

echo "== a count-in"
configure_capture ', "countdownSeconds": 3'; sleep 1.5; take_announcements >/dev/null; ostrobar capture record; sleep 0.9; screenshot Virtual-1 capture-count; expect "a screen reader is told that the recording starts in 3 seconds" "$(take_announcements | cut -d';' -f1)" "Recording starts in 3 seconds"; COUNT_BEFORE=$(request_count '^recorder'); click $(stop_point); move_cursor 900 600
expect "cancelled by its ■" "$(take_announcements | grep -o 'The countdown was cancelled')" "The countdown was cancelled"; sleep 3; expect "no recording starts after the countdown was cancelled" "$(request_count '^recorder')" "$COUNT_BEFORE"; screenshot Virtual-1 capture-counted
ostrobar capture record; expect "or it goes on" "$(wait_until 'request_count "^recorder"' $((COUNT_BEFORE + 1)))" $((COUNT_BEFORE + 1)); ostrobar capture stopRecording; expect "the recording after the countdown is stopped and saved" "$(wait_until 'grep -c "The recording is saved" "$TEST_DIR/notifications"' 3)" 3

echo "== the replay buffer"
expect "'capture replay' answers on" "$(ostrobar capture replay)" on; expect "the replay is on" "$(wait_until 'ostrobar capture replayState' on)" on; expect "as it's set" "$(last_request recorder | grep -c -- '-w Virtual-1 -r 30 -replay-storage ram')" 1; sleep 0.5; screenshot Virtual-1 capture-replay
ostrobar capture saveReplay; expect "'capture saveReplay' saves the replay, and a notification says so" "$(wait_until 'grep -c "The replay is saved" "$TEST_DIR/notifications"' 1)" 1; expect "'capture setReplay false' turns the replay off, and its unit ends" "$(ostrobar capture setReplay false) $(wait_until 'systemctl --user is-active ostrobar-replay' inactive)" "off inactive"

echo "== streaming"
ostrobar capture stream >/dev/null; expect "without an address" "$(wait_until 'grep -c "The live stream couldn.t start not set up yet" "$TEST_DIR/notifications"' 1)" 1
click $(open_point); sleep 0.5; move_focus_to 'Set up' >/dev/null; press_key $SPACE; sleep 0.6; screenshot Virtual-1 capture-address; timeout 5 wtype made_up_key; press_key $ENTER; expect "its key goes into the keyring" "$(wait_until 'cat "$TEST_DIR/secret"' rtmp://live.twitch.tv/app/made_up_key)" rtmp://live.twitch.tv/app/made_up_key; expect "and not into a file or the log" "$(grep -rl made_up_key "$TEST_DIR/config" "$TEST_DIR/state" "$BAR_LOG" | wc -l)" 0; press_key $ESC; move_cursor 900 600
expect "'capture stream' starts the live stream" "$(ostrobar capture stream) $(wait_until 'ostrobar capture streamState' on)" "on on"; expect "the live stream goes to the saved address and key" "$(last_request recorder | grep -c 'rtmp://live.twitch.tv/app/made_up_key')" 1; sleep 1; screenshot Virtual-1 capture-live; expect "the tab says Live" "$(tab_text capture 0.4 | grep -c 'Live$')" 1; ostrobar capture stream >/dev/null; expect "'capture stream' again ends the live stream" "$(wait_until 'ostrobar capture streamState' off)" off

echo "== another app has the screen"
echo '[{"id": 7, "info": {"props": {"node.name": "xdph-streaming-1"}}}]' >>"$TEST_DIR/pipewire-objects"; expect "the tab says that another app records or shares the screen" "$(wait_until 'tab_text capture 0.4 | grep -c "recorded or shared"' 1)" 1; screenshot Virtual-1 capture-shared; echo '[{"id": 7, "info": null}]' >>"$TEST_DIR/pipewire-objects"; expect "the tab stops saying that the screen is shared" "$(wait_until 'tab_text capture 0.4 | grep -c "recorded or shared"' 0)" 0

echo "== what captures leave out"
is_area_black() { "$REAL_GRIM" -g "${1:-2,2 200x26}" - | magick - -format '%[fx:maxima < 0.02 ? 1 : 0]' info:; }
move_cursor 900 600; expect "the bar is in them" "$(is_area_black)" 0; click $(open_point); sleep 0.5; move_focus_to 'Hide the bar' >/dev/null; press_key $SPACE; press_key $ESC; move_cursor 900 600
expect "hiding the bar in captures is written in the config" "$(config_value captures)" '{"bar": "leftOut"}'; expect "the bar isn't" "$(wait_until is_area_black 1)" 1; timeout 5 hyprctl reload >/dev/null; sleep 1.5; expect "nor when Hyprland has read its config again" "$(wait_until is_area_black 1)" 1
stop_bar; find "$TEST_DIR/state" -name choices.json -delete; CAPTURE_STATE_DIR=$TEST_DIR/state/ostrobar/pills/capture; expect "the pill keeps its choices where the test writes them" "$([ -d "$CAPTURE_STATE_DIR" ] && echo there)" there; echo '{"screen": true, "sound": "both"}' >"$CAPTURE_STATE_DIR/choices.json"; "$BIN" >>"$BAR_LOG" 2>&1 & BAR_PID=$!; disown; sleep 2.5; record_focus
COUNT_BEFORE=$(request_count '^recorder'); ostrobar capture record; expect "the screen goes through the picker then" "$(wait_until 'request_count "cli start-replay-recording"' 1) $(last_request recorder | grep -c -- '-w portal -restore-portal-session yes .*-a default_output|default_input')" "1 1"
sleep 0.5; ostrobar capture stopRecording; expect "and is saved by its own name" "$(wait_until 'request_count "cli stop-replay-recording"' 1) $(wait_until 'grep -c "The recording is saved" "$TEST_DIR/notifications"' 4)" "1 4"; expect_none "and not by the recorder's" Own "$TEST_DIR/bin/gsr-cli" <(ls "$TEST_DIR/videos")
touch "$TEST_DIR/recorder-ends-early"; COUNT_BEFORE=$(ls "$TEST_DIR/videos" | wc -l); ostrobar capture record; expect "saved too when the recorder ends by itself" "$(wait_until 'grep -c "The recording is saved" "$TEST_DIR/notifications"' 5) $(($(ls "$TEST_DIR/videos" | wc -l) - COUNT_BEFORE))" "5 1"; expect_none "that one too by its own name" Video_2026-01-01 "$TEST_DIR/bin/gpu-screen-recorder" <(ls "$TEST_DIR/videos")
echo '{"screen": false, "sound": "none"}' >"$CAPTURE_STATE_DIR/choices.json"; stop_bar; start_bar; COUNT_BEFORE=$(request_count 'cli start-replay-recording'); ostrobar capture record; expect "an area isn't recorded straight from the screen then" "$(wait_until 'request_count "cli start-replay-recording"' $((COUNT_BEFORE + 1))) $(last_request recorder | grep -c -- '-w portal')" "$((COUNT_BEFORE + 1)) 1"; ostrobar capture stopRecording; sleep 1
configure_capture; expect "in them again" "$(wait_until is_area_black 0)" 0
python3 - "$CONFIG" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); config["captures"] = {"pills": {"clock": "leftOut"}}; json.dump(config, open(sys.argv[1], "w"))
P
expect "one hidden pill takes the whole bar out of them" "$(wait_until is_area_black 1)" 1; stop_bar; configure_capture; start_bar; expect "turned off while the bar isn't running: in them again" "$(wait_until is_area_black 0)" 0

echo "== a hidden app"
set_captures() { python3 - "$CONFIG" "$1" <<'P'
import json, sys
config = json.load(open(sys.argv[1])); config["captures"] = json.loads(sys.argv[2]); json.dump(config, open(sys.argv[1], "w"))
P
}
kitty --class private.app -o background=#ffffff sleep 60 >/dev/null 2>&1 & WINDOW_PID=$!; sleep 2
window_middle=$(hyprctl clients -j | python3 -c 'import json, sys; window = next(window for window in json.load(sys.stdin) if window["class"] == "private.app"); (x, y), (width, height) = window["at"], window["size"]; print(f"{x + width // 2 - 50},{y + height // 2 - 50} 100x100")')
expect "an app is seen in captures" "$(is_area_black "$window_middle")" 0
set_captures '{"apps": {"private.app": "blackBox"}}'; expect "a black box is there instead" "$(wait_until 'is_area_black "$window_middle"' 1)" 1; expect "and the bar is hidden too" "$(is_area_black)" 1; set_captures '{"bar": "shown", "apps": {"private.app": "blackBox"}}'; expect "unless the user wants it shown" "$(wait_until is_area_black 0) $(is_area_black "$window_middle")" "0 1"
set_captures '{"bar": "shown", "apps": {"privateXapp": "blackBox"}}'; expect "the name isn't a pattern, and the app is seen again" "$(wait_until 'is_area_black "$window_middle"' 0)" 0
kill $WINDOW_PID
finish
