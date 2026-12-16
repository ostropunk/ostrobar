# bash trial/pictures.sh gtk|egui: every state, top and bottom, as pictures
. ~/dev/rs/trial/probe.sh
K=$1; rm -f $SHOTS/$K-*
begin $K || exit 1
to 300 700; shot $K-closed
i=0; for p in list drawing fields; do say open $i peek; sleep 0.6; shot $K-$p-peek; say open $i full; sleep 0.6; shot $K-$p-full; i=$((i+1)); done
say open 0 full; sleep 0.5; say update; sleep 0.3; shot $K-list-updated; say close; sleep 0.5; shot $K-closed-again
end; grep -v '^action' /tmp/trial.log | tail -25
begin $K --bottom || exit 1
say open 0 full; sleep 0.6; shot $K-bottom-list; say open 2 full; sleep 0.6; shot $K-bottom-fields; end
