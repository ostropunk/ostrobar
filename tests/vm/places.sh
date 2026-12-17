# bash tests/vm/places.sh: the bar's place and your home: set, moved, kept in the keyring and forgotten, by commands and in ⚙ with the
# keyboard. The keyring and the weather's service are stand-ins: nothing here touches a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SHOTS:?}"/*.png
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir "$T/bin" "$T/keyring"; : >"$T/asked"
# curl: never an answer
printf '#!/bin/sh\ngrep "^url" >>"%s/asked"; echo "curl: (6) no" >&2; exit 6\n' "$T" >"$T/bin/curl"
# the keyring is $T/keyring: a file each. $T/locked: it won't be unlocked; $T/none: there isn't one. `clear` says nothing of what's locked, as the real one
cat >"$T/bin/secret-tool" <<K
#!/bin/sh
do=\$1; for account; do :; done
case \$do in
    lookup) [ -e "$T/locked" ] && exit 1; cat "$T/keyring/\$account" 2>/dev/null ;;
    store) [ -e "$T/locked" ] && exit 1; sleep 0.3; cat >"$T/keyring/\$account" ;;
    clear) [ -e "$T/locked" ] || rm -f "$T/keyring/\$account" ;;
esac
K
cat >"$T/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Collection*) [ -e "$T/locked" ] && echo "b true" || echo "b false"; exit ;; *SearchItems*) ;; *) exec /usr/bin/busctl "\$@" ;; esac
[ -e "$T/none" ] && exit 1
for account; do :; done
if [ -e "$T/keyring/\$account" ]; then echo 'aoao 0 1 "/org/7"'; else echo 'aoao 0 0'; fi
B
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
o() { timeout 20 "$BIN" "$@" 2>&1; }
key() { for k in "$@"; do ydotool key $k:1 $k:0; sleep 0.12; done; sleep 0.4; }
on() { tail -1 "$T/focus"; }
says() { python3 - "$CONFIG" "$1" <<'P'
import json, re, sys
print(json.dumps(json.loads(re.sub(r"^\s*//.*$", "", open(sys.argv[1]).read(), flags=re.M)).get(sys.argv[2])))
P
}
kept() { cat "$T/keyring/$1" 2>/dev/null; }
to() { n=0; until on | grep -q "$1" || [ $((n += 1)) -gt 30 ]; do key $TAB; done; on; }
TAB=15 ENTER=28 SPACE=57 DOWN=108 ESC=1
config <<<'{ "bar": { "left": ["weather"], "right": ["settings"] } }'; cp "$CONFIG" "$T/first"
begin; point 600 600; sleep 0.5; python3 "$(dirname "$0")/focus.py" >"$T/focus" 2>&1 & LISTENS=$!; sleep 2.5

echo "== by commands"
ok "the one it comes with" "$(o location get)" "Stockholm 59.33 18.07"; ok "no home" "$(o location home)" ""; ok "nothing's written" "$(cmp "$CONFIG" "$T/first" && echo same)" same
ok "home, into the keyring" "$(o location setHome 'Storgatan 1' 10.1234567 -20.5)" "kept in the keyring"; ok "and there it is" "$(kept home)" '{"name":"Storgatan 1","lat":10.123457,"lon":-20.5}'
sleep 0.5; ok "the config only says so" "$(says home) $(says location)" '"keyring" null'; ok "asked for" "$(o location home)" "Storgatan 1 10.123457 -20.5"
o location set Första 1 1 >/dev/null & o location set Andra 2 2 >/dev/null & sleep 0.1; o location set Tredje 3 3 >/dev/null; sleep 0.5; ok "three at once: it's the last" "$(o location get) $(kept location | grep -c Tredje)" "Tredje 3 3 1"
sleep 1; ok "the weather's told" "$(tail -1 "$T/asked" | grep -c 'lon/3.0000/lat/3.0000')" 1
o location atHome true; sleep 1; ok "at home" "$(o location get) $(says location)" 'Storgatan 1 10.123457 -20.5 "home"'; ok "one is kept, not two" "$(ls "$T/keyring")" home; ok "the weather's told that" "$(tail -1 "$T/asked" | grep -c 'lon/-20.5000')" 1
o location clearHome; sleep 0.5; ok "no home: the bar stays" "$(o location get) $(says location) $(says home) $(ls "$T/keyring")" 'Storgatan 1 10.123457 -20.5 "keyring" null location'
o location setHome Hemma 7 7 >/dev/null; o location set Ute 8 8 >/dev/null; o location atHome true & sleep 0.02; o location clearHome & sleep 0.02; ok "one right after another goes by what the first wrote" "$(o location get) $(says location) $(says home)" 'Hemma 7 7 "keyring" null'
o location set 'Storgatan 1' 10.123457 -20.5 >/dev/null
ok "what isn't a place" "$(o location set Nowhere 91 0 | head -1)" "ostrobar-rs: that isn't one of:"; ok "home without one" "$(o location atHome true | grep -c "there's no home yet")" 1

echo "== a keyring that stays locked, and none"
touch "$T/locked"; cp "$CONFIG" "$T/was"; ok "locked" "$(o location setHome Hemligt 5 5)" "ostrobar-rs: the keyring wasn't unlocked: nothing's changed"; ok "it isn't written out instead" "$(cmp "$CONFIG" "$T/was" && echo same) $(grep -rl Hemligt "$T/config" "$T/state" | wc -l)" "same 0"
rm "$T/locked"; touch "$T/none"; ok "one that isn't running, with a place in it" "$(o location setHome Hemligt 5 5) $(cmp "$CONFIG" "$T/was" && echo same)" "ostrobar-rs: the keyring your places are in isn't running: nothing's changed same"
cp "$T/first" "$CONFIG"; sleep 1.2; ok "none" "$(o location setHome Hemma 5 5)" "kept in config.json as text: there's no keyring"; sleep 0.5; ok "as text" "$(says home)" '{"name": "Hemma", "lat": 5, "lon": 5}'; rm "$T/none"

echo "== in the settings, with the keyboard"
o settings section units; sleep 0.8; shot Virtual-1 units; ok "units" "$(to Temperature)" "toggle button: Temperature: Celsius (°C) *"; key $SPACE $DOWN $ENTER; sleep 0.8; ok "another" "$(says units)" '{"temperature": "fahrenheit"}'; key $ESC $ESC
o settings section privacy; sleep 0.8; shot Virtual-1 privacy
to "Move them" >/dev/null; key $SPACE; sleep 1.2; ok "the keyboard's on what's there now" "$(on)" "label: Your places are kept in the keyring, encrypted."; ok "into the keyring" "$(says home) $(kept home | grep -c Hemma)" '"keyring" 1'; shot Virtual-1 privacy-keyring
ok "still open" "$(o bar pills | grep -c '"open":"full"')" 1; to "place: " >/dev/null; echo "     $(on)"; key $SPACE $DOWN $ENTER; sleep 1.2; ok "at home" "$(says location)" '"home"'
ok "where isn't in what ⚙ was told" "$(grep -cE 'Hemma|Storgatan|10\.12' "$LOG")" 0
to "^button: Forget" >/dev/null; key $SPACE; sleep 0.4; ok "it asks, on what changes nothing" "$(on)" "button: Keep it"; shot Virtual-1 privacy-ask; key $SPACE; sleep 0.4; ok "kept" "$(on | grep -c 'Forget everything') $(ls "$T/keyring")" "1 home"
touch "$T/locked"; key $SPACE; to "Yes" >/dev/null; key $SPACE; sleep 1.2; shot Virtual-1 privacy-locked; ok "the keyboard's still there" "$(on | grep -c 'button: Forget everything')" 1; ok "locked: it stays, and the config says so" "$(ls "$T/keyring") $(says home)" 'home "keyring"'; rm "$T/locked"
to "^button: Forget" >/dev/null; key $SPACE; to "Yes" >/dev/null; key $SPACE; sleep 1.2; shot Virtual-1 privacy-forgotten
ok "forgotten" "$(ls "$T/keyring" | wc -l) $(says home) $(says location)" "0 null null"; ok "nowhere else either" "$(grep -rlE 'Hemma|Storgatan|10\.12' "$T/config" "$T/state" | wc -l)" 0
ok "the bar's where it comes from" "$(o location get)" "Stockholm 59.33 18.07"
ok "no words missing" "$(grep -c "isn't in languages" "$LOG")" 0; grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
