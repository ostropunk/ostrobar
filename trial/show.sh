# bash trial/show.sh: the trial to look at and try with the mouse, 2 min: DP-2, workspace 5. No keyboard.
HERE=$(dirname "$(readlink -f "$0")"); export TRIAL=$HERE/../recordings/trial TRIAL_GUEST=1 TRIAL_ONLY=DP-2
say() { timeout 5 python3 -c 'import socket,sys,os
s=socket.socket(socket.AF_UNIX); s.settimeout(4); s.connect(os.environ["XDG_RUNTIME_DIR"]+"/ostrobar-trial.sock")
s.sendall((" ".join(sys.argv[1:])+"\n").encode()); s.recv(9)' "$@"; }
go() { timeout 5 hyprctl dispatch "hl.dsp.focus({ $1 })" >/dev/null; }
was=$(hyprctl monitors -j | python3 -c 'import json,sys; print(next(m["activeWorkspace"]["id"] for m in json.load(sys.stdin) if m["name"]=="DP-2"))')
go 'monitor = "DP-2"'; go 'workspace = 5'
trap 'pkill -x trial-gtk; go "monitor = \"DP-2\""; go "workspace = $was"' EXIT
for k in gtk; do
    timeout 150 $HERE/target/release/trial-$k >/tmp/ostrobar-shots/show-$k.log 2>&1 &
    sleep 2; pgrep -x trial-$k >/dev/null || { echo "$k didn't start"; cat /tmp/ostrobar-shots/show-$k.log; exit 1; }
    notify-send -t 8000 "The trial" "Top right, under the bar. It shows its cards slowly first."
    for i in 0 1 2; do say open $i peek; sleep 4; say open $i full; sleep 6; done; say close; sleep 1
    notify-send -t 8000 "$k: your turn" "Hover and click for a minute and a half. Typing is off."
    sleep 87; say quit; sleep 2
done
notify-send -t 5000 "Toolkit trial" "Done: back to workspace $was."
