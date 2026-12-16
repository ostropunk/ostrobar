# bash trial/musts.sh gtk|egui: the must-pass checks
. ~/dev/rs/trial/probe.sh
K=$1; HERE=~/dev/rs/trial
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
active() { hyprctl activewindow -j | python3 -c 'import json,sys; print(json.load(sys.stdin).get("class","(none)"))'; }
pgrep -x kitty >/dev/null || { hyprctl dispatch 'hl.dsp.exec_cmd("kitty --class under sh -c \"cat > /tmp/under.txt\"")' >/dev/null; sleep 2; }
begin $K || exit 1
rm -f /tmp/under.txt; pkill -x kitty; sleep 0.5; hyprctl dispatch 'hl.dsp.exec_cmd("kitty --class under sh -c \"cat > /tmp/under.txt\"")' >/dev/null; sleep 1.5
echo "== tree, the fields"; say open 2 full; sleep 1; timeout 20 python3 $HERE/musts_orca.py tree
echo "== typing: events on the bus"
timeout 20 python3 $HERE/musts_orca.py listen 6 >/tmp/listen.txt 2>&1 & sleep 1
wtype 'abc'; sleep 0.3; wtype -k Tab; sleep 0.3; wtype 'hunter2'; sleep 0.3; wtype -k Return; sleep 0.3; shot $K-typed
wait %2 2>/dev/null; sleep 5; cat /tmp/listen.txt
echo "== the secret anywhere?"; grep -c hunter2 /tmp/listen.txt /tmp/trial.log
echo "== what the pill was told"; grep '^action' /tmp/trial.log | tail -5
echo "== Esc closes, the keyboard goes back to the window"
wtype -k Escape; sleep 0.6; echo "window has so far: $(cat /tmp/under.txt)"; shot $K-esc; to 300 500; wtype 'under'; wtype -k Return; sleep 0.5; echo "window got: $(tail -1 /tmp/under.txt)  active: $(active)"
echo "== click through beside the open card, and a click there closes it"
say open 0 full; sleep 0.6; to 1000 200; sleep 0.2; to 1005 205; sleep 0.3; to 300 300; sleep 0.2; export YDOTOOL_SOCKET=/tmp/ydotool.sock; ydotool click 0xC0 >/dev/null; sleep 0.8
wtype 'through'; wtype -k Return; sleep 0.5; echo "window got: $(tail -1 /tmp/under.txt)"; shot $K-through
echo "== hover opens, leaving closes"
to 1100 16; sleep 0.9; shot $K-hover; to 300 500; sleep 1; shot $K-left
end; grep -v '^action\|^frames' /tmp/trial.log | tail
