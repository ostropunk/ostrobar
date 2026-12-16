# bash trial/drop.sh gtk|egui: a drop-down by keyboard alone (↓ Enter, then Tab Enter), and Esc in its list
. ~/dev/rs/trial/probe.sh
K=$1; to 300 600
for way in Down Tab; do
    begin $K || exit 1; say open 2 full; sleep 0.9; for i in 1 2 3; do wtype -k Tab; sleep 0.15; done
    wtype -k space; sleep 0.6; shot $K-drop-$way; wtype -k $way; sleep 0.3; [ $way = Tab ] && { wtype -k Tab; sleep 0.3; }
    wtype -k Return; sleep 0.5; shot $K-dropped-$way
    echo "$way: $(grep '^action server' /tmp/trial.log || echo nothing chosen)"; end
done
begin $K; say open 2 full; sleep 0.9; for i in 1 2 3; do wtype -k Tab; sleep 0.15; done
wtype -k space; sleep 0.5; wtype -k Escape; sleep 0.6; shot $K-drop-esc; end
