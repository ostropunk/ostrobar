# bash tests/vm/config.sh: the config changed while a card is open, and changed by the pills, with everything else in it as it was.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,giver} "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial; : >"$HEARD"
o() { timeout 20 "$BIN" "$@" 2>&1; }
fields='{ "recorded": { "play": "fields" } }'
open() { o bar pills | grep -o '"open":"[a-z]*"' | paste -sd,; }
said() { tail -1 "$HEARD" | grep -o '"value": .*' | tr -d '}'; }
config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [$fields, \"giver\"] } }"; begin; point 600 600
python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2

echo "== a card that's open"
click 40 17; sleep 0.6; wtype An; sleep 0.3; shot Virtual-1 before
config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields], \"right\": [\"clock\"] } }"; sleep 1.5; shot Virtual-1 moved
ok "it stays, though its pill has moved" "$(open)" '"open":"full"'; wtype na; sleep 0.3; ok "what's typed goes on" "$(said)" '"value": "Anna"'
config <<<"{ \"theme\": \"gruvbox/light\", \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields], \"right\": [\"clock\"] } }"; sleep 1.5; shot Virtual-1 light
ok "in another theme too" "$(open)" '"open":"full"'; ydotool key 107:1 107:0; wtype B; sleep 0.3; ok "with the keyboard where it was, and what's typed" "$(said)" '"value": "AnnaB"'
: >"$HEARD"; o theme set nord >/dev/null; sleep 0.5; ok "by a command as well" "$(open)" '"open":"full"'; ok "and the pill isn't told of any of it" "$(grep -cE 'opened|closed' "$HEARD")" 0
config <<<'{ "keyboardPeek": false, "bar": { "left": ["example", "giver"] } }'; sleep 1.5; ok "its pill gone, so is the card" "$(open)" ""; wtype x; ok "and nothing else is wrong" "$(kill -0 $BAR && echo fine)" fine
config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [\"example\", \"giver\", $fields] } }"; sleep 1.5; o bar nav; sleep 0.4
config <<<"{ \"keyboardPeek\": false, \"keyboardStart\": \"recorded\", \"bar\": { \"left\": [$fields, \"example\", \"giver\"] } }"; sleep 1.5; ok "the keyboard stays on its pill" "$(tail -1 "$T/focus")" "button: Fields: Sign in"; ydotool key 106:1 106:0; sleep 0.4; ok "and goes on from there" "$(tail -1 "$T/focus")" "button: Example"; ydotool key 1:1 1:0

echo "== a pill keeps its settings"
rm "$CONFIG"; mkdir "$T/dotfiles"; cat >"$T/dotfiles/config.json" <<'C'
// mine: do not touch
{
    "theme": "nord/dark",   // for now
    "bar": {
        "left": [
            "example",
            // two of these
            { "giver": { "word": "one", "yields": false } },
            { "box": [{ "giver": {
                // a comment of its own
                "word": "two"
            } }, "clock"] }
        ],
        "right": ["giver"],     // and one without
    },
}
C
chmod 640 "$T/dotfiles/config.json"; ln -s "$T/dotfiles/config.json" "$CONFIG"; cp "$T/dotfiles/config.json" "$T/was"; sleep 1.6
changed() { diff "$T/was" "$T/dotfiles/config.json" | grep '^[<>]' | sed 's/  */ /g' | paste -sd' '; cp "$T/dotfiles/config.json" "$T/was"; }
ok "three instances" "$(o giver words)" '{"giver": "one", "giver 2": "two", "giver 3": "none"}'
o giver set "giver 2" word '"TWO"' >/dev/null; sleep 0.8; ok "only its own entry" "$(changed)" '< "word": "two" > "word": "TWO"'; ok "and it's told" "$(o giver words)" '{"giver": "one", "giver 2": "TWO", "giver 3": "none"}'
o giver set "giver 3" word '"three"' >/dev/null; sleep 0.8; ok "one without any" "$(changed)" '< "right": ["giver"], // and one without > "right": [{ "giver": { "word": "three" } }], // and one without'
o giver set giver word null >/dev/null; sleep 0.8; ok "back to its default" "$(changed)" '< { "giver": { "word": "one", "yields": false } }, > { "giver": { "yields": false } },'
ok "the link is a link, and nobody else may read it" "$([ -L "$CONFIG" ] && stat -c %a "$T/dotfiles/config.json")" 640; ok "nothing's left beside it" "$(ls "$T/dotfiles")" config.json
o giver set giver nope 1 >/dev/null; o giver set "giver 9" word 1 >/dev/null; sleep 0.6; ok "a setting it doesn't have, an instance there isn't" "$(changed)$(grep -c "can't be kept" "$LOG")" 2
sed 's/nord/gruvbox/' "$T/was" >"$T/dotfiles/config.json"; o giver set "giver 2" word '"later"' >/dev/null; sleep 1; ok "what's just been written by hand isn't lost" "$(grep -c 'gruvbox/dark\|"later"' "$T/dotfiles/config.json")" 2
echo '{ "bar": ' >"$T/dotfiles/config.json"; sleep 0.1; o giver set "giver 2" word '"x"' >/dev/null; sleep 0.8; ok "a broken file is left alone" "$(cat "$T/dotfiles/config.json")" '{ "bar": '
rm "$CONFIG"; sleep 1.6; ok "no config at all, and the bar goes on" "$(kill -0 $BAR && echo fine)" fine
grep -E "WARNING|CRITICAL|panick|^error" "$LOG" | sort | uniq -c
echo "$BAD failed"
