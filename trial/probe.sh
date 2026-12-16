# In the VM: what both trials are put through the same way. . trial/probe.sh; begin gtk [--bottom]
export TRIAL=$HOME/dev/rs/recordings/trial
SHOTS=/tmp/shots; mkdir -p $SHOTS
say() { timeout 5 python3 -c 'import socket,sys,os
s=socket.socket(socket.AF_UNIX); s.settimeout(4); s.connect(os.environ["XDG_RUNTIME_DIR"]+"/ostrobar-trial.sock")
s.sendall((" ".join(sys.argv[1:])+"\n").encode()); print(s.recv(9).decode().strip()) if 0 else s.recv(9)' "$@"; }
begin() { # the old bar out of the way, the trial on
    pkill -x qs; pkill -x "trial-(gtk|egui)"; sleep 0.5
    ~/dev/rs/trial/target/release/trial-$1 $2 >/tmp/trial.log 2>&1 &
    PID=$!; sleep 2; kill -0 $PID || { cat /tmp/trial.log; return 1; }
}
end() { say quit; sleep 0.5; kill $PID 2>/dev/null; }
shot() { timeout 10 grim -g "0,0 1280x800" $SHOTS/$1.png; }
to() { timeout 5 hyprctl dispatch "hl.dsp.cursor.move({x = $1, y = $2})" >/dev/null; }
