# bash tests/vm/pills.sh: ⚙'s page with the pills' own settings, with the keyboard; and what becomes of the config.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
TABS=90
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/sky "$T/config/ostrobar/pills/"
type() { ydotool key 29:1 30:1 30:0 29:0; key "$@" 28; sleep 1; }
changed() { diff "$T/was" "$CONFIG" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$CONFIG" "$T/was"; }
cat >"$CONFIG" <<'C'
{
    "bar": {
        "left": ["example", "sky"],     // mine
        "right": [{ "sky": { "warnAt": 70, "yields": true } }, "settings"]
    }
}
C
cp "$CONFIG" "$T/was"; begin; listen

o settings section pills; sleep 0.8; shot Virtual-1 pills
to "button: Sky"; key $SPACE; sleep 0.5; shot Virtual-1 sky
to "*Source: *"; ok "the one that doesn't apply isn't there" "$(grep -c contact "$T/focus")" 0
key $SPACE $DOWN 28; sleep 1; ok "its source" "$(changed)" '< "left": ["example", "sky"], // mine > "left": ["example", { "sky": { "provider": "metno" } }], // mine'; shot Virtual-1 metno
to "*contact*"; type 45; ok "a text" "$(changed | grep -o '> .*')" '> "left": ["example", { "sky": { "provider": "metno", "contact": "x" } }], // mine'
to "*Warn at*"; type 48; ok "write a number: nothing's written" "$(changed)" ""; key $TAB; ydotool key 42:1 15:1 15:0 42:0; sleep 0.4; ok "and it's said, on coming back to it" "$(on)" "text: Warn at (%): write a number"; shot Virtual-1 wrong
type 10 6; ok "a number, and the pill has it" "$(changed | grep -o '"warnAt": 95')" '"warnAt": 95'; shot Virtual-1 number
to "*mounts*"; type 30 51 48; ok "a list" "$(changed | grep -o '"mounts": \[[^]]*\]')" '"mounts": ["a", "b"]'
to "*dots*"; key $SPACE; sleep 0.8; ok "on and off" "$(changed | grep -o '"dots": [a-z]*')" '"dots": false'
key $SPACE; sleep 0.8; ok "and back, it's gone from the config" "$(changed | grep -o '> .*' | grep -c dots)" 0
o settings section pills; to "*Source: *"; key $SPACE $UP 28; sleep 1; ok "another source takes what went with it along" "$(changed | grep -o '> .*')" '> "left": ["example", { "sky": { "warnAt": 95, "mounts": ["a", "b"] } }], // mine'
o settings section pills; to "*Extra*"; key $SPACE; sleep 1; ok "an extra" "$(changed | grep -o '"extras".*')" '"extras": { "sky.now": true },'
to "*Opens as*"; key $SPACE $DOWN $DOWN 28; sleep 1; ok "as a panel" "$(changed | grep -o '"opensAs": "[a-z]*"')" '"opensAs": "panel"'; shot Virtual-1 last
ok "the other Sky is as it was" "$(grep -c '"right": \[{ "sky": { "warnAt": 70, "yields": true } }, "settings"\]' "$CONFIG")" 1
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -E "CRITICAL|panick|^error|didn't|ERROR" "$LOG" | cut -c1-200 | head -5
echo "$BAD failed"
