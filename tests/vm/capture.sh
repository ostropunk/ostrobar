# bash tests/vm/capture.sh: screenshots, recordings, the replay buffer and streaming. The recorder, the screenshot's tools and the keyring are
# stand-ins; what captures leave out of the bar is looked at for real.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS 2>/dev/null; systemctl --user stop ostrobar-{recording,replay,stream} 2>/dev/null; rm -rf "${T:?}" "$XDG_RUNTIME_DIR/ostrobar/capture"' EXIT
soon() { for _ in $(seq "${3:-60}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
made() { printf '#!/bin/sh\n%s\n' "$2" >"$T/bin/$1"; chmod +x "$T/bin/$1"; }
mkdir "$T/bin" "$T/shots" "$T/videos"; export PATH=$T/bin:$PATH; : >"$T/asked"; : >"$T/said"; : >"$T/pw"; magick -size 320x200 gradient:orange-navy "$T/shot.png"
made slurp "echo slurp \$* >>$T/asked; cat >$T/boxes; [ ! -e $T/esc ] && echo '10,20 300x200'"
# The pill's pictures are made up. The test's own are real.
GRIM=$(command -v grim); made grim "case \$* in *' -') echo grim \$* >>$T/asked; cat $T/shot.png ;; *) exec $GRIM \"\$@\" ;; esac"; made hyprpicker "echo hyprpicker \$* >>$T/asked; exec sleep 77"; made satty "echo satty \$* >>$T/asked"; made xdg-open "echo opened \$* >>$T/asked"; made wl-copy "cat >$T/copied; sleep 66 >/dev/null 2>&1 &"
# The button that is used is written to $T/uses
made notify-send "echo \$* >>$T/said; cat $T/uses 2>/dev/null; rm -f $T/uses"; made pw-dump "exec tail -n +1 -f $T/pw"
cat >"$T/bin/gpu-screen-recorder" <<R
#!/bin/bash
# Works as the real recorder: a recording is written when it is told to stop, but the replay buffer only when it is asked to
echo "recorder \$*" >>$T/asked; [ -e $T/breaks ] && { echo "gsr error: made to fail"; exit 1; }
for a in "\$@"; do [ "\$before" = -o ] && out=\$a; before=\$a; done
[ -e $T/dies ] && { rm $T/dies; echo film >"\$out/Video_2026-01-01_00-00-00.mp4"; echo 'gsr info: new state: "streaming"'; sleep 3; exit 0; }
trap 'case "\$*" in *" -r "*|*rtmp*) ;; *) echo film >"\$out" ;; esac; exit 0' INT
echo 'gsr info: new state: "streaming"'; while :; do sleep 0.1; done
R
cat >"$T/bin/gsr-cli" <<R
#!/bin/sh
echo "cli \$3" >>$T/asked; case \$3 in save-replay) echo film >$T/videos/Replay.mp4; echo $T/videos/Replay.mp4 ;; stop-replay-recording) echo film >$T/videos/Own.mp4; echo $T/videos/Own.mp4 ;; esac
R
cat >"$T/bin/secret-tool" <<R
#!/bin/sh
case \$1 in store) cat >$T/secret ;; lookup) [ -s $T/secret ] && cat $T/secret ;; clear) rm -f $T/secret ;; esac
R
REAL=$(command -v busctl); cat >"$T/bin/busctl" <<R
#!/bin/sh
case "\$*" in *SearchItems*) [ -s $T/secret ] && echo 'aoao 1 "/one" 0' || echo 'aoao 0 0' ;; *) exec $REAL "\$@" ;; esac
R
chmod +x "$T"/bin/*
asked() { grep -c -- "$1" "$T/asked"; }
last() { grep "^$1" "$T/asked" | tail -1; }
mkconf() { config <<<"{ \"bar\": { \"left\": [{ \"capture\": { \"shotFolder\": \"$T/shots\", \"videoFolder\": \"$T/videos\"$1 } }, \"clock\"] }, \"hoverPeek\": true, \"theme\": \"gruvbox/light\"$2 }"; }
name() { o bar navTo capture >/dev/null; sleep 0.4; on; key $ESC; }
mkconf; begin; listen
at() { o bar pills | python3 -c 'import json, sys; t = next(p for p in json.load(sys.stdin) if p["pill"] == "capture"); print(round(t["x"] + 14), round(t["y"] + t["height"] / 2))'; }
# The ■ is last on the tab.
stopat() { o bar pills | python3 -c 'import json, sys; t = next(p for p in json.load(sys.stdin) if p["pill"] == "capture"); print(round(t["x"] + t["width"] - 13), round(t["y"] + t["height"] / 2))'; }

echo "== a screenshot"
shot Virtual-1 capture-tab; echo edit >"$T/uses"; o capture shot area; ok "an area, on a screen that stands still" "$(soon 'asked "^grim"' 1) $(cut -d' ' -f1- "$T/asked" | grep '^hyprpicker\|^slurp\|^grim' | paste -sd';')" "1 hyprpicker -r -z;slurp -d;grim -g 10,20 300x200 -"; ok "and it moves again" "$(soon 'pgrep -fc "^sleep 77"' 0)" 0
ok "saved, copied and told" "$(soon 'ls "$T/shots" | wc -l' 1) $(soon 'cmp "$T/copied" "$T/shot.png" && echo same' same) $(soon 'grep -c "The screenshot is saved" "$T/said"' 1)" "1 same 1"; ok "its button" "$(soon 'asked "^satty --filename $T/shots/"' 1)" 1
o capture shot screen; ok "the screen" "$(soon 'last grim' 'grim -o Virtual-1 -')" "grim -o Virtual-1 -"
kitty --class shotme sleep 20 >/dev/null 2>&1 & WINDOW=$!; sleep 2; want=$(hyprctl clients -j | python3 -c 'import json, sys; w = next(w for w in json.load(sys.stdin) if w["class"] == "shotme"); print("{},{} {}x{}".format(*w["at"], *w["size"]))')
o capture shot window; ok "a window" "$(soon 'last slurp' 'slurp -r') $(grep -cx -- "$want" "$T/boxes")" "slurp -r 1"; kill $WINDOW
sleep 1; N=$(ls "$T/shots" | wc -l); touch "$T/esc"; o capture shot area; sleep 1; ok "Esc saves nothing" "$(ls "$T/shots" | wc -l) $(grep -c "The screenshot failed" "$T/said")" "$N 0"; rm "$T/esc"
ok "another word" "$(o capture shot all)" "ostrobar: shot area|window|screen"
click $(at); sleep 0.6; shot Virtual-1 capture-card; ok "the last one is in the card" "$(reach 'Open the last')" "button: Open the last screenshot"; key $ESC; point 900 600

echo "== a recording"
announced >/dev/null; o capture record; ok "an area, with the desktop's sound" "$(soon 'asked "^recorder"' 1) $(last recorder | cut -d' ' -f2-10)" "1 -w region -region 300x200+10+20 -a default_output -f 60 -o"; sleep 0.5; ok "said" "$(announced)" "The recording has started"
sleep 1.5; shot Virtual-1 capture-recording; ok "in words, without the time" "$(name | grep -c 'Recording$')" 1
end; "$BIN" >>"$LOG" 2>&1 & BAR=$!; disown; sleep 2.5; listen; ok "it goes on over a restart" "$(name | grep -c 'Recording$')" 1; ok "and what was copied can still be pasted" "$([ "$(pgrep -fc "^sleep 66")" -gt 0 ] && echo yes)" yes; pkill -f "^sleep 66"
click $(at); sleep 0.6; shot Virtual-1 capture-card-recording; ok "a click on the pill opens the card, and it goes on" "$(name | grep -c 'Recording$')" 1; key $ESC; point 900 600
click $(stopat); point 900 600; ok "its ■ stops it, and it's saved" "$(soon 'grep -c "The recording is saved" "$T/said"' 1) $(cat "$T"/videos/*.mp4)" "1 film"; ok "the bar is as before" "$(soon 'name | grep -c Recording' 0)" 0
touch "$T/breaks"; o capture record; ok "one that fails says why" "$(soon 'grep -o "The recording failed.*" "$T/said"' "The recording failed gsr error: made to fail")" "The recording failed gsr error: made to fail"; rm "$T/breaks"
click $(at); sleep 0.5; reach 'Recording: Area' >/dev/null; key $RIGHT; ok "the screen, as a choice" "$(on)" "toggle button: Recording: Screen"; key $SPACE; ok "Record, apart from the choices" "$(reach 'Record$')" "button: Record"; shot Virtual-1 capture-chosen; N=$(asked '^recorder')
key $SPACE; point 900 600; ok "it records what's chosen" "$(soon 'asked "^recorder"' $((N + 1))) $(last recorder | grep -c -- '-w region')" "$((N + 1)) 0"; o capture stop >/dev/null; ok "saved" "$(soon 'grep -c "The recording is saved" "$T/said"' 2)" 2

echo "== a count-in"
mkconf ', "countIn": 3'; sleep 1.5; announced >/dev/null; o capture record; sleep 0.9; shot Virtual-1 capture-count; ok "said" "$(announced | cut -d';' -f1)" "Recording starts in 3 seconds"; N=$(asked '^recorder'); click $(stopat); point 900 600
ok "cancelled by its ■" "$(announced | grep -o 'The countdown was cancelled')" "The countdown was cancelled"; sleep 3; ok "nothing began" "$(asked '^recorder')" "$N"; shot Virtual-1 capture-counted
o capture record; ok "or it goes on" "$(soon 'asked "^recorder"' $((N + 1)))" $((N + 1)); o capture stop; ok "stopped" "$(soon 'grep -c "The recording is saved" "$T/said"' 3)" 3

echo "== the replay buffer"
ok "on" "$(o capture replay)" on; ok "it is" "$(soon 'o capture replayState' on)" on; ok "as it's set" "$(last recorder | grep -c -- '-w Virtual-1 -r 30 -replay-storage ram')" 1; sleep 0.5; shot Virtual-1 capture-replay
o capture save; ok "saved" "$(soon 'grep -c "The replay is saved" "$T/said"' 1)" 1; ok "off" "$(o capture setReplay false) $(soon 'systemctl --user is-active ostrobar-replay' inactive)" "off inactive"

echo "== streaming"
o capture stream >/dev/null; ok "without an address" "$(soon 'grep -c "The live stream couldn.t start not set up yet" "$T/said"' 1)" 1
click $(at); sleep 0.5; reach 'Set up' >/dev/null; key $SPACE; sleep 0.6; shot Virtual-1 capture-address; timeout 5 wtype made_up_key; key $ENTER; ok "its key goes into the keyring" "$(soon 'cat "$T/secret"' rtmp://live.twitch.tv/app/made_up_key)" rtmp://live.twitch.tv/app/made_up_key; ok "and not into a file or the log" "$(grep -rl made_up_key "$T/config" "$T/state" "$LOG" | wc -l)" 0; key $ESC; point 900 600
ok "live" "$(o capture stream) $(soon 'o capture streamState' on)" "on on"; ok "there" "$(last recorder | grep -c 'rtmp://live.twitch.tv/app/made_up_key')" 1; sleep 1; shot Virtual-1 capture-live; ok "in words" "$(name | grep -c 'Live$')" 1; o capture stream >/dev/null; ok "ended" "$(soon 'o capture streamState' off)" off

echo "== another app has the screen"
echo '[{"id": 7, "info": {"props": {"node.name": "xdph-streaming-1"}}}]' >>"$T/pw"; ok "said" "$(soon 'name | grep -c "recorded or shared"' 1)" 1; shot Virtual-1 capture-shared; echo '[{"id": 7, "info": null}]' >>"$T/pw"; ok "no more" "$(soon 'name | grep -c "recorded or shared"' 0)" 0

echo "== what captures leave out"
dark() { "$GRIM" -g "${1:-2,2 200x26}" - | magick - -format '%[fx:maxima < 0.02 ? 1 : 0]' info:; }
point 900 600; ok "the bar is in them" "$(dark)" 0; click $(at); sleep 0.5; reach 'Hide the bar' >/dev/null; key $SPACE; key $ESC; point 900 600
ok "written" "$(says captures)" '{"noBar": true}'; ok "the bar isn't" "$(soon dark 1)" 1; timeout 5 hyprctl reload >/dev/null; sleep 1.5; ok "nor when Hyprland has read its config again" "$(soon dark 1)" 1
end; find "$T/state" -name choices.json -delete; D=$(dirname "$(find "$T/state" -name last.json | head -1)"); echo '{"screen": true, "sound": "both"}' >"$D/choices.json"; "$BIN" >>"$LOG" 2>&1 & BAR=$!; disown; sleep 2.5; listen
N=$(asked '^recorder'); o capture record; ok "the screen goes through the picker then" "$(soon 'asked "cli start-replay-recording"' 1) $(last recorder | grep -c -- '-w portal -restore-portal-session yes .*-a default_output|default_input')" "1 1"
sleep 0.5; o capture stop; ok "and is saved by its own name" "$(soon 'asked "cli stop-replay-recording"' 1) $(soon 'grep -c "The recording is saved" "$T/said"' 4) $(ls "$T/videos" | grep -c Own)" "1 4 0"
touch "$T/dies"; N=$(ls "$T/videos" | wc -l); o capture record; ok "saved too when the recorder ends by itself" "$(soon 'grep -c "The recording is saved" "$T/said"' 5) $(($(ls "$T/videos" | wc -l) - N)) $(ls "$T/videos" | grep -c Video_2026-01-01)" "5 1 0"
mkconf; ok "in them again" "$(soon dark 0)" 0
python3 - "$CONFIG" <<'P'
import json, sys
its = json.load(open(sys.argv[1])); its["captures"] = {"noBar": True}; json.dump(its, open(sys.argv[1], "w"))
P
ok "out of them" "$(soon dark 1)" 1; end; mkconf; begin; ok "turned off while the bar isn't running: in them again" "$(soon dark 0)" 0
grep -a 'warn:\|error:\|WARN\|panicked\|CRITICAL' "$LOG" | head -5; echo "$BAD failed"
