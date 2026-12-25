# bash tests/vm/system.sh: the computer's load, with work of its own to see and a stand-in for nvidia-smi.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $BUSY_PID $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
matches_or_shows() { grep -qE "$2" <<<"$1" && echo yes || echo "no: $1"; }
nvidia_smi_count() { pgrep -fc "^/bin/sh $TEST_DIR/bin/nvidia-smi"; }
cpu_ticks() { awk '{print $14 + $15}' "/proc/$(pgrep -x ostrobar-system)/stat"; }
mkdir "$TEST_DIR/bin"; cat >"$TEST_DIR/bin/nvidia-smi" <<S
#!/bin/sh
echo "\$*" >>"$TEST_DIR/requests"
while :; do echo "NVIDIA GeForce RTX 3080, 12, 78, 1804, 10240"; sleep 1; done
S
chmod +x "$TEST_DIR/bin/nvidia-smi"; cp "$(command -v bash)" "$TEST_DIR/bin/busywork"; export PATH=$TEST_DIR/bin:$PATH
write_config <<<'{ "bar": { "left": ["clock", { "system": { "updateEverySeconds": 1, "show": ["cpu", "ram", "temp"] } }] }, "hoverPeek": true }'
"$TEST_DIR/bin/busywork" -c 'while :; do :; done' & BUSY_PID=$!
start_bar; sleep 2.5

echo "== on the bar"
READINGS=$(ostrobar system get); expect "its readings ($READINGS)" "$(matches_or_shows "$READINGS" '^cpu [0-9]+% · ram [0-9]+% \([0-9]+\.[0-9] GiB\)( · [0-9]+°C)?$')" yes
expect "the CPU works" "$([ "$(sed 's/cpu \([0-9]*\)%.*/\1/' <<<"$READINGS")" -gt 5 ] && echo yes)" yes
RAM_USED=$(free -b | awk '/^Mem/ {printf "%.0f", ($2 - $7) / $2 * 100}'); RAM_SHOWN=$(sed 's/.*ram \([0-9]*\)%.*/\1/' <<<"$READINGS"); expect "the memory, as free has it ($RAM_USED)" "$([ $((RAM_USED - RAM_SHOWN)) -le 3 ] && [ $((RAM_SHOWN - RAM_USED)) -le 3 ] && echo yes)" yes
expect "nothing else is read" "$(nvidia_smi_count)" 0; screenshot Virtual-1 system-tab

echo "== the card"
SYSTEM_POINT="$(tab_center system)"
: >"$TEST_DIR/requests"; move_cursor $SYSTEM_POINT; expect "resting on it: its card" "$(wait_until 'tab_value system "tab[\"open\"]"' peek)" peek
expect "the GPU is followed, once" "$(wait_until nvidia_smi_count 1)" 1; expect "every second, and started once" "$(grep -o -- "-lms [0-9]*" "$TEST_DIR/requests")" "-lms 1000"
move_cursor 900 600; expect "and no longer when it's closed" "$(wait_until nvidia_smi_count 0)" 0
record_focus; expect "the tab says what the numbers are" "$(matches_or_shows "$(tab_text system)" 'System: CPU [0-9]+%, RAM [0-9]+%')" yes; move_cursor 900 600
click $SYSTEM_POINT; sleep 5; screenshot Virtual-1 system-card
expect "the card says how much the CPU is used" "$(matches_or_shows "$(move_focus_to 'CPU [0-9]')" 'CPU [0-9]+%')" yes
expect "the card says how much memory is used, of how much" "$(matches_or_shows "$(move_focus_to RAM)" 'RAM [0-9]+%, [0-9.]+ of [0-9.]+ gigabytes')" yes
expect "the card says the GPU's load and temperature" "$(matches_or_shows "$(move_focus_to RTX)" 'RTX 3080, 12%, 78°C$')" yes
expect "the one that works" "$(matches_or_shows "$(move_focus_to busywork) $(focused_description)" 'busywork CPU [0-9.]+%, [0-9.]+ megabytes')" yes
expect "the bar's own" "$(matches_or_shows "$(move_focus_to 'this bar')" 'this bar: [0-9.]+ megabytes RAM, [0-9.]+% CPU')" yes
TICKS_BEFORE=$(cpu_ticks); sleep 5; TICKS_AFTER=$(cpu_ticks); echo "     its own CPU while the card is open: $(((TICKS_AFTER - TICKS_BEFORE) * 2)) ‰ of a core"
press_key $ESC; expect "Esc closes it" "$(wait_until 'tab_value system "tab[\"open\"]"' None)" None; expect "and the GPU is left alone" "$(wait_until nvidia_smi_count 0)" 0
TICKS_BEFORE=$(cpu_ticks); sleep 5; TICKS_AFTER=$(cpu_ticks); echo "     and closed: $(((TICKS_AFTER - TICKS_BEFORE) * 2)) ‰"

echo "== its settings"
write_config <<<'{ "bar": { "left": ["clock", { "system": { "updateEverySeconds": 1, "show": ["ram"] } }] }, "language": "sv", "units": { "temperature": "fahrenheit" } }'
sleep 2; screenshot Virtual-1 system-ram; expect "only the memory: narrower" "$(tab_value system 'tab["width"] < 80')" True
mv "$TEST_DIR/bin/nvidia-smi" "$TEST_DIR/bin/gone"; click $(tab_center system); sleep 3; screenshot Virtual-1 system-swedish
expect "without nvidia-smi it goes on" "$(matches_or_shows "$(ostrobar system get)" '^cpu')" yes
finish
