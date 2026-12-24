# bash tests/vm/system.sh: the computer's load, with work of its own to see and a stand-in for nvidia-smi.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $WORK $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
has() { grep -qE "$2" <<<"$1" && echo yes || echo "no: $1"; }
# there WHAT: checks that the tab shows WHAT
there() { o bar pills | python3 -c "import json, sys; t = next(p for p in json.load(sys.stdin) if p['pill'] == 'system'); print($1)"; }
gpus() { pgrep -fc "^/bin/sh $T/bin/nvidia-smi"; }
used() { awk '{print $14 + $15}' "/proc/$(pgrep -x ostrobar-system)/stat"; }
mkdir "$T/bin"; cat >"$T/bin/nvidia-smi" <<S
#!/bin/sh
echo "\$*" >>"$T/asked"
while :; do echo "NVIDIA GeForce RTX 3080, 12, 78, 1804, 10240"; sleep 1; done
S
chmod +x "$T/bin/nvidia-smi"; cp "$(command -v bash)" "$T/bin/busywork"; export PATH=$T/bin:$PATH
config <<<'{ "bar": { "left": ["clock", { "system": { "interval": 1, "show": ["cpu", "ram", "temp"] } }] }, "hoverPeek": true }'
"$T/bin/busywork" -c 'while :; do :; done' & WORK=$!
begin; sleep 2.5

echo "== on the bar"
SAYS=$(o system get); ok "its readings ($SAYS)" "$(has "$SAYS" '^cpu [0-9]+% · ram [0-9]+% \([0-9]+\.[0-9] GiB\)( · [0-9]+°C)?$')" yes
ok "the CPU works" "$([ "$(sed 's/cpu \([0-9]*\)%.*/\1/' <<<"$SAYS")" -gt 5 ] && echo yes)" yes
RAM=$(free -b | awk '/^Mem/ {printf "%.0f", ($2 - $7) / $2 * 100}'); SAID=$(sed 's/.*ram \([0-9]*\)%.*/\1/' <<<"$SAYS"); ok "the memory, as free has it ($RAM)" "$([ $((RAM - SAID)) -le 3 ] && [ $((SAID - RAM)) -le 3 ] && echo yes)" yes
ok "nothing else is read" "$(gpus)" 0; shot Virtual-1 system-tab

echo "== the card"
AT="$(there 'round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2)')"
: >"$T/asked"; point $AT; ok "resting on it: its card" "$(soon 'there "t[\"open\"]"' peek)" peek
ok "the GPU is followed, once" "$(soon gpus 1)" 1; ok "every second, and started once" "$(grep -o -- "-lms [0-9]*" "$T/asked")" "-lms 1000"
point 900 600; ok "and no longer when it's closed" "$(soon gpus 0)" 0
listen; ok "the tab says what the numbers are" "$(has "$(o bar navTo system >/dev/null; sleep 0.6; on; key $ESC)" 'System: CPU [0-9]+%, RAM [0-9]+%')" yes; point 900 600
click $AT; sleep 5; shot Virtual-1 system-card
ok "the CPU" "$(has "$(reach 'CPU [0-9]')" 'CPU [0-9]+%')" yes
ok "the memory" "$(has "$(reach RAM)" 'RAM [0-9]+%, [0-9.]+ of [0-9.]+ gigabytes')" yes
ok "the GPU" "$(has "$(reach RTX)" 'RTX 3080, 12%, 78°C$')" yes
ok "the one that works" "$(has "$(reach busywork) $(more)" 'busywork CPU [0-9.]+%, [0-9.]+ megabytes')" yes
ok "the bar's own" "$(has "$(reach 'this bar')" 'this bar: [0-9.]+ megabytes RAM, [0-9.]+% CPU')" yes
A=$(used); sleep 5; B=$(used); echo "     its own CPU while the card is open: $(((B - A) * 2)) ‰ of a core"
key $ESC; ok "Esc closes it" "$(soon 'there "t[\"open\"]"' None)" None; ok "and the GPU is left alone" "$(soon gpus 0)" 0
A=$(used); sleep 5; B=$(used); echo "     and closed: $(((B - A) * 2)) ‰"

echo "== its settings"
config <<<'{ "bar": { "left": ["clock", { "system": { "interval": 1, "show": ["ram"] } }] }, "language": "sv", "units": { "temperature": "fahrenheit" } }'
sleep 2; shot Virtual-1 system-ram; ok "only the memory: narrower" "$(there 't["width"] < 80')" True
mv "$T/bin/nvidia-smi" "$T/bin/gone"; click $(there 'round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2)'); sleep 3; shot Virtual-1 system-swedish
ok "without nvidia-smi it goes on" "$(has "$(o system get)" '^cpu')" yes
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
