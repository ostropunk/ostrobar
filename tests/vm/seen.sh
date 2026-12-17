# bash tests/vm/seen.sh: a pill is told when nobody can see it: the user is away, or there's no room for it.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; noscreen small; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$REPO"/tests/vm/{giver,taker} "$T/config/ostrobar/pills/"; export HEARD=/dev/null SEEN=$T/seen; : >"$SEEN"
told() { ok "$1" "$(paste -sd' ' "$SEEN")" "$2"; : >"$SEEN"; }
bars='"bar": { "left": ["clock", "example", "giver", "taker"] }, "giveWay": ["hide taker"]'

echo "== away"
config <<<"{ $bars, \"awayAfter\": 0.05 }"; point 600 600; begin; told "at its start" True
sleep 3; told "no input for 3 s" False
point 610 600; sleep 0.5; told "back" True
sleep 4; told "away again" False
config <<<"{ $bars, \"awayAfter\": 0 }"; sleep 1.5; told "never away: back at once" True; sleep 4; told "and not again" ""

echo "== no room"
screen small 200x600 3000x0
config <<<"{ $bars, \"awayAfter\": 0, \"monitors\": { \"Virtual-1\": false } }"; sleep 2; shot small seen-narrow; told "hidden on the only bar" False
config <<<"{ $bars, \"awayAfter\": 0 }"; sleep 2; told "there's room on another" True
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
