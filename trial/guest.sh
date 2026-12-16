# bash trial/guest.sh gtk|egui MONITOR MONITOR-X MONITOR-Y WIDTH: on a desktop in use. No keyboard, no pointer, ~15 s.
K=$1; HERE=$(dirname "$(readlink -f "$0")"); export TRIAL=$HERE/../recordings/trial TRIAL_GUEST=1 TRIAL_ONLY=$2
OUT=/tmp/ostrobar-shots; mkdir -p $OUT; LOG=$OUT/$K-$2.log
say() { timeout 5 python3 -c 'import socket,sys,os
s=socket.socket(socket.AF_UNIX); s.settimeout(4); s.connect(os.environ["XDG_RUNTIME_DIR"]+"/ostrobar-trial.sock")
s.sendall((" ".join(sys.argv[1:])+"\n").encode()); s.recv(9)' "$@"; }
timeout 60 $HERE/target/release/trial-$K >$LOG 2>&1 & sleep 2
PID=$(pgrep -n -x trial-$K) || { cat $LOG; exit 1; }
trap 'say quit; sleep 0.3; kill $PID 2>/dev/null' EXIT
pss() { awk '/^Pss:/{p=$2} /^Private_Dirty/{d=$2} END{printf "PSS %.0f MB, its own %.0f MB\n", p/1024, d/1024}' /proc/$PID/smaps_rollup; }
shot() { timeout 10 grim -g "$(($3 + $5 - $6 - 40)),$(($4 + 45)) ${6}x$7" $OUT/$K-$2-$1.png; }
echo "closed: $(pss)"
for r in 1 2; do for i in 0 1 2; do
    say open $i full; sleep 1
    [ $r = 1 ] && case $i in 0) shot list $2 $3 $4 $5 600 400 ;; 1) shot drawing $2 $3 $4 $5 800 390 ;; 2) shot fields $2 $3 $4 $5 560 330 ;; esac
done; done
echo "open: $(pss)"; nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader | grep "^$PID" ; nvidia-smi | grep "trial-$K" | awk '{print "GPU", $(NF-1)}'
say close; sleep 0.8
a=$(awk '{print $14+$15}' /proc/$PID/stat); sleep 4; b=$(awk '{print $14+$15}' /proc/$PID/stat); echo "closed again: $(pss), CPU over 4 s: $(( (b-a)*10 )) ms"
grep -v '^action' $LOG
