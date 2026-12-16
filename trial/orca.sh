# bash trial/orca.sh gtk|egui: what Orca says
. ~/dev/rs/trial/probe.sh
K=$1; rm -f /tmp/orca.out; pkill -x orca; sleep 0.5
begin $K || exit 1
setsid orca --debug-file /tmp/orca.out >/dev/null 2>&1 & sleep 6
say open 2 full; sleep 1.5; wtype ab; sleep 0.5; wtype -k Tab; sleep 0.8; wtype s3cr3t; sleep 0.8
for i in 1 2 3 4 5; do wtype -k Tab; sleep 0.7; done; wtype -k Escape; sleep 0.5
say open 0 full; sleep 1.2; wtype -k Tab; sleep 0.7
say open 1 full; sleep 1.2; wtype -k Tab; sleep 0.8; wtype -k Tab; sleep 0.8
end; pkill orca; sleep 0.5
grep -E "SPEECH OUTPUT|SPEECH.*Speaking" /tmp/orca.out | sed 's/^.*SPEECH/SPEECH/' | head -60
echo "secret in what's said: $(grep -E 'SPEECH' /tmp/orca.out | grep -c s3cr3t)"; rm -f /tmp/orca.out
