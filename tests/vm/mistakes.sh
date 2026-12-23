# bash tests/vm/mistakes.sh: mistakes in the pills' settings, made by hand; and the buttons on ⚠ that correct them.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
wrong() { o config problems | sed 's/ (.*config.json\(:[0-9]*\)\?)$/ @\1/'; }
many() { o config problems | grep -c 'config.json'; }
to() { local n=0; until on | grep -qF "$1" || [ $((n += 1)) -gt 25 ]; do key $TAB; done; on | grep -cF "$1"; }
# fix NAME: presses the button with that name on ⚠'s card
fix() { o bar navTo configCheck >/dev/null; sleep 0.4; key $SPACE; sleep 0.6; to "$1"; shot Virtual-1 "mistakes-$2"; key $SPACE; sleep 1.2; [ "$2" = settings ] || key $ESC $ESC; }
config <<'C'
{
    // mine
    "bar": {
        "left": [
            { "button": { "id": "lamp", "on": "true",
                // asks it
                "chek": "true" } }, // the lamp
            { "button": { "id": "lamp", "on": "false" } },
            { "button": { "id": "odd", "off": "true" } }
        ],
        "right": ["settings"]
    },
    "clock": { "sideText": true }
}
C
listen; begin; sleep 1.5; shot Virtual-1 mistakes
cp "$CONFIG" "$T/was"; ok "four" "$(soon many 4)" 4; wrong | sed 's/^/     /'
ok "each with something to do" "$(o bar navTo configCheck >/dev/null; sleep 0.4; key $SPACE; sleep 0.6; to 'Change it in the settings'; shot Virtual-1 mistakes-first; key $ESC $ESC)" 1
ok "nothing's written by itself" "$(cmp "$CONFIG" "$T/was" && echo same)" same
ok "the misspelled one" "$(fix 'Change it to "check"' rename) $(grep -c '"check": "true" } }, // the lamp' "$CONFIG") $(soon many 3)" "1 1 3"
ok "the id that's there twice" "$(fix 'Give it "id": "1"' id) $(grep -c '"id": "1", "on": "false"' "$CONFIG") $(soon many 2)" "1 1 2"
ok "the one beside the bar" "$(fix 'Put it on the bar' place) $(grep -c '^    "clock"' "$CONFIG") $(soon many 1) $(o bar pills | grep -c '"pill":"clock"')" "1 0 1 1"
ok "the comments stay" "$(grep -c '// mine\|// the lamp\|// asks it' "$CONFIG")" 3
ok "what the pill says" "$(wrong | grep -c 'odd: it has a command for turning off, but none for turning on')" 1
ok "its page" "$(fix 'Change it in the settings' settings) $(open)" '1 "open":"full"'; shot Virtual-1 mistakes-page; o settings close >/dev/null
sed -i 's/"id": "odd", "off": "true"/"id": "odd", "on": "mv ~ \/nowhere", "off": "true"/' "$CONFIG"; sleep 2; ok "one that's too dangerous" "$(wrong | grep -c 'too dangerous.*mv ~ /nowhere')" 1
sed -i 's/mv ~ \/nowhere/true/' "$CONFIG"; ok "all is well" "$(soon many 0)" 0; sleep 0.5; shot Virtual-1 mistakes-none
grep -iE 'error|panick|refus' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
