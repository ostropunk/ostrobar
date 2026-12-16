# bash tests/vm/bad.sh [FAULT…]: a pill that misbehaves, one way at a time. Each time it's only that pill that suffers:
# the example beside it keeps its program and takes clicks, and the bar's memory stays level.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")/badPill" "$T/config/ostrobar/pills/"
SLICE=/sys/fs/cgroup/user.slice/user-$(id -u).slice/user@$(id -u).service/app.slice/app-ostrobarrs.slice
bad() { pgrep -f 'python3 /.*/badPill/pill\.py' | head -1; }
scopes() { ls -d "$SLICE"/*.scope 2>/dev/null | wc -l; }
with() { config <<<"{ \"bar\": { \"left\": [\"example\"], \"right\": [{ \"badPill\": { \"do\": \"$1\" } }] } }"; }
without() { config <<<'{ "bar": { "left": ["example"] } }'; }
memory() { awk '/^Pss:/{printf "%d", $2/1024}' /proc/$BAR/smaps_rollup; }
strip() { grim -g "${2:-0,0 110x34}" "$T/l.png"; grim -g "1170,0 110x34" "$T/r.png"; magick "$T/l.png" "$T/r.png" +append "$SHOTS/$1.png"; }
busy() { local a b; a=$(awk '{print $14+$15}' /proc/$1/stat); sleep ${2:-3}; b=$(awk '{print $14+$15}' /proc/$1/stat); echo $(((b - a) / ${2:-3})); }   # per cent
count() { grep -c -- "$1" "$LOG"; }
well() {   # the example, meanwhile: its program, and how soon a click shows
    ok "  the example runs on" "$(pill)" "$PILL"
    point 600 400; grim -g "0,0 90x34" -t ppm - | md5sum >"$T/a"; point 30 17; ydotool click 0xC0 >/dev/null; point 600 400; sleep 0.2
    grim -g "0,0 110x34" -t ppm - | md5sum >"$T/b"; ok "  and takes a click" "$(cmp -s "$T/a" "$T/b" && echo no || echo yes)" yes
    local now; now=$(memory); ok "  the bar's memory is level ($START → $now MB)" "$((now < START + 15))" 1
}
try() {
    echo "== $1"; with well; begin; sleep 1.5; PILL=$(pill); START=$(memory); GOOD=$(bad); ok "  it runs well first" "$([ -n "$GOOD" ] && echo yes)" yes
}
each() {
case $1 in
limits) try limits
    ok "two scopes" "$(scopes)" 2
    s=$(ls -d "$SLICE"/*badPill.scope); ok "64 MB, half a core, no swap" "$(cat $s/memory.max $s/cpu.max $s/memory.swap.max | tr '\n' ' ')" "67108864 50000 100000 0 "
    s=$(ls -d "$SLICE"/*example.scope); ok "the usual ones" "$(cat $s/memory.max $s/cpu.max | tr '\n' ' ')" "536870912 100000 100000 " ;;
crash) try crash; with crash; sleep 2.2; strip crash-waits; sleep 22
    ok "started five times, then no more" "$(count 'badPill: ended')" 5; ok "said so" "$(count 'it stays stopped')" 1
    ok "its own words are in the log" "$(count 'badPill: on purpose')" 5; strip crash-stopped; well
    click 1255 17; sleep 0.5; strip crash-card "0,0 400x34"; ydotool key 57:1 57:0; sleep 0.6; ok "the button on its card starts it again" "$(count 'badPill: ended')" 6 ;;
once) try once; with once; sleep 3; strip once; ok "one crash, and then it's well" "$(count 'badPill: ended') $(count 'stays stopped')" "1 0"; ok "it runs" "$([ -n "$(bad)" ] && echo yes)" yes; well ;;
nonsense) try nonsense; with nonsense; sleep 2; strip nonsense; grep 'badPill' "$LOG" | cut -c1-150
    ok "still the same program" "$(count 'badPill: ended')" 0; well ;;
"nothing good") echo "== nothing good"; with "nothing good"; begin; sleep 1; strip nothing-good; PILL=$(pill); START=$(memory)
    ok "a warning where it would have been" "$(magick "$T/r.png" -crop 1x1+75+17 +repage -format '%[hex:p{0,0}]' info: | cut -c1-6 | grep -vc 111111) $(count 'badPill: ended')" "1 0"; well ;;
flood) try flood; with flood; sleep 4; strip flood; b=$(bad)
    echo "     the bar $(busy $BAR) % of a core, the pill $(busy $b) %"; ok "the bar isn't kept busy" "$(($(busy $BAR) < 30))" 1
    ok "nor its log" "$(($(wc -l <"$LOG") < 250))" 1; well ;;
memory) try memory; with memory; sleep 4; grep 'badPill: ended' "$LOG" | head -1; ok "stopped at its limit" "$(($(count 'more than its 64 MB') > 0))" 1; well ;;
processor) try processor; with processor; sleep 1.5; b=$(busy "$(bad)"); ok "held to half a core ($b %)" "$((b < 60))" 1; well ;;
hang) try hang; with hang; sleep 1.5; h=$(bad); point 600 400; strip hang-before; click 1255 17; sleep 1; well; sleep 4.5; strip hang; ok "said not to answer" "$(count "badPill: doesn't answer")" 1
    sleep 11; strip hang-after; ok "started again" "$(count "badPill: ended (it didn't answer)") $([ "$(bad)" != "$h" ] && [ -n "$(bad)" ] && echo other)" "1 other"; well ;;
slow) try slow; with slow; sleep 1.5; h=$(bad); click 1255 17; sleep 5.5; strip slow; sleep 4; strip slow-after; ok "marked, and well again by itself" "$(count "doesn't answer") $(bad)" "1 $h"; well ;;
helper) try helper; with helper; sleep 1.5; ok "what it started is gone with it" "$(pgrep -fc '^sleep 1234')" 0; well ;;
stay) try stay; with stay; sleep 1.5; s=$(bad); without; sleep 3.5; ok "one that won't end is ended" "$(kill -0 $s 2>/dev/null && echo there || echo gone)" gone; well
    with stay; sleep 1.5; a=$(date +%s%N); end; b=$(date +%s%N); ok "and doesn't hold the bar's end up ($(((b - a) / 1000000)) ms)" "$(((b - a) / 1000000 < 2800))" 1; ok "nothing is left" "$(scopes)" 0 ;;
killed) try "the bar killed"; with stay; sleep 1.5; kill -9 $BAR; sleep 0.5; ok "one that hangs is left" "$(scopes)" 1; with well; begin; sleep 1; ok "and stopped by the next bar" "$(count 'left by an earlier bar') $(scopes)" "1 2" ;;
changed) try changed; touch "$T/config/ostrobar/pills/badPill/pill.py"; sleep 1.5; ok "a changed program is started again" "$([ "$(bad)" != "$GOOD" ] && echo other)" other; ok "not as a crash" "$(count 'badPill: ended')" 0; well ;;
missing) echo "== missing"; config <<<'{ "language": "sv", "bar": { "left": ["example", "nopill", "clock", "later"], "wrong": 1 } }'; begin; strip missing "0,0 400x34"; shot Virtual-1 missing-all; grep '^warn' "$LOG"
    mkdir -p "$T/config/ostrobar/pills/later"; printf 'from ostrobar import Pill\npill = Pill()\npill.show(text="here", icon="folder")\npill.run()\n' >"$T/config/ostrobar/pills/later/pill.py"; sleep 1.8; strip missing-later "0,0 400x34"; ok "one that's made later comes by itself" "$(count 'later: started')" 1 ;;
python) echo "== python"; config <<<'{ "language": "sv", "bar": { "left": ["pythonExample", { "pythonExample": { "warnAt": 0.01 } }] } }'; begin; sleep 1; strip python "0,0 400x34"; p=$(pgrep -fc 'python3 /.*/pythonExample/pill\.py'); ok "a program for each entry" "$p" 2
    config <<<'{ "language": "en", "bar": { "left": ["pythonExample"] } }'; sleep 2; ok "and one is left, in another language" "$(pgrep -fc 'python3 /.*/pythonExample/pill\.py')" 1; strip python-one "0,0 400x34"
    awk '/^Pss:/{printf "     a Python pill: %.1f MB\n", $2/1024}' /proc/$(pgrep -f 'python3 /.*/pythonExample/pill\.py' | head -1)/smaps_rollup ;;
esac
grep -E "panick|CRITICAL|WARNING" "$LOG"; kill -0 $BAR 2>/dev/null && end
}
if [ $# = 0 ]; then set -- limits crash once nonsense "nothing good" flood memory processor hang slow helper stay killed changed missing python; fi
for fault in "$@"; do each "$fault"; done
echo "$BAD failed"
