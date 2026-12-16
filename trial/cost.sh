# bash trial/cost.sh gtk|egui: memory (PSS) and idle CPU, closed and after every card has been open
. ~/dev/rs/trial/probe.sh
pss() { awk '/^Pss:/{p=$2} /^Private_Dirty/{d=$2} END{printf "PSS %.0f MB, its own %.0f MB\n", p/1024, d/1024}' /proc/$PID/smaps_rollup; }
cpu() { a=$(awk '{print $14+$15}' /proc/$PID/stat); sleep 10; b=$(awk '{print $14+$15}' /proc/$PID/stat); echo "CPU over 10 s: $(( (b-a) * 10 )) ms"; }
to 300 600; begin $1 || exit 1; sleep 1; echo "closed: $(pss), $(cpu)"
for r in 1 2 3; do for i in 0 1 2; do say open $i full; sleep 0.6; done; done
echo "a full card open: $(pss), $(cpu)"
say close; sleep 1; echo "closed again: $(pss), $(cpu)"; grep ^frames /tmp/trial.log; end; ls -l ~/dev/rs/trial/target/release/trial-$1 | awk '{print $5}'
