# bash tests/vm/bar-and-home-place.sh: the bar's place and your home: set, moved, kept in the keyring and forgotten, by commands and in ⚙ with the
# keyboard. The keyring and the weather's service are stand-ins: nothing here touches a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; rm -f "${SCREENSHOT_DIR:?}"/*.png
trap 'stop_bar; kill $FOCUS_RECORDER_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir "$TEST_DIR/bin" "$TEST_DIR/keyring"; : >"$TEST_DIR/requests"
# A stand-in for curl that never answers
printf '#!/bin/sh\ngrep "^url" >>"%s/requests"; echo "curl: (6) no" >&2; exit 6\n' "$TEST_DIR" >"$TEST_DIR/bin/curl"
# The keyring is the folder $TEST_DIR/keyring, with a file for each secret. With $TEST_DIR/locked, it can't be unlocked, and with $TEST_DIR/no-keyring, there is no keyring. As with the real program, `clear` doesn't say when something is locked
cat >"$TEST_DIR/bin/secret-tool" <<K
#!/bin/sh
action=\$1; for account; do :; done
case \$action in
    lookup) [ -e "$TEST_DIR/locked" ] && exit 1; cat "$TEST_DIR/keyring/\$account" 2>/dev/null ;;
    store) [ -e "$TEST_DIR/locked" ] && exit 1; sleep 0.3; cat >"$TEST_DIR/keyring/\$account" ;;
    clear) [ -e "$TEST_DIR/locked" ] || rm -f "$TEST_DIR/keyring/\$account" ;;
esac
K
cat >"$TEST_DIR/bin/busctl" <<B
#!/bin/sh
case "\$*" in *Service\ Collections) [ ! -e "$TEST_DIR/no-keyring" ]; exit ;; *Collection*) [ -e "$TEST_DIR/locked" ] && echo "b true" || echo "b false"; exit ;; *SearchItems*) ;; *) exec /usr/bin/busctl "\$@" ;; esac
[ -e "$TEST_DIR/no-keyring" ] && exit 1
for account; do :; done
if [ -e "$TEST_DIR/keyring/\$account" ]; then echo 'aoao 0 1 "/org/7"'; else echo 'aoao 0 0'; fi
B
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
saved_secret() { cat "$TEST_DIR/keyring/$1" 2>/dev/null; }
write_config <<<'{ "bar": { "left": ["weather"], "right": ["settings"] } }'; cp "$CONFIG" "$TEST_DIR/first-config"
start_bar; record_focus

echo "== by commands"
expect "the one it comes with" "$(ostrobar location get)" "Stockholm 59.33 18.07"; expect "'location getHome' prints nothing before there is one" "$(ostrobar location getHome)" ""; expect "reading the places leaves the config as it was" "$(cmp "$CONFIG" "$TEST_DIR/first-config" && echo same)" same
expect "home, into the keyring" "$(ostrobar location setHome 'Storgatan 1' 10.1234567 -20.5)" "saved in the keyring"; expect "and there it is" "$(saved_secret home)" '{"name":"Storgatan 1","lat":10.123457,"lon":-20.5}'
sleep 0.5; expect "the config only says so" "$(config_value home) $(config_value location)" '"keyring" null'; expect "'location getHome' prints the home that's in the keyring" "$(ostrobar location getHome)" "Storgatan 1 10.123457 -20.5"
ostrobar location set Första 1 1 >/dev/null & ostrobar location set Andra 2 2 >/dev/null & sleep 0.1; ostrobar location set Tredje 3 3 >/dev/null; sleep 0.5; expect "three at once: it's the last" "$(ostrobar location get) $(saved_secret location | grep -c Tredje)" "Tredje 3 3 1"
sleep 1; expect "the weather's told" "$(tail -1 "$TEST_DIR/requests" | grep -c 'lon/3.0000/lat/3.0000')" 1
ostrobar location setAtHome true; sleep 1; expect "'location setAtHome true' uses the home's position, and the config says home" "$(ostrobar location get) $(config_value location)" 'Storgatan 1 10.123457 -20.5 "home"'; expect "one is kept, not two" "$(ls "$TEST_DIR/keyring")" home; expect "the weather's told that" "$(tail -1 "$TEST_DIR/requests" | grep -c 'lon/-20.5000')" 1
ostrobar location clearHome; sleep 0.5; expect "no home: the bar stays" "$(ostrobar location get) $(config_value location) $(config_value home) $(ls "$TEST_DIR/keyring")" 'Storgatan 1 10.123457 -20.5 "keyring" null location'
ostrobar location setHome Hemma 7 7 >/dev/null; ostrobar location set Ute 8 8 >/dev/null; ostrobar location setAtHome true & sleep 0.02; ostrobar location clearHome & sleep 0.02; expect "one right after another goes by what the first wrote" "$(ostrobar location get) $(config_value location) $(config_value home)" 'Hemma 7 7 "keyring" null'
ostrobar location set 'Storgatan 1' 10.123457 -20.5 >/dev/null
expect "what isn't a place" "$(ostrobar location set Nowhere 91 0 | head -1)" "ostrobar: that isn't one of:"; expect "home without one" "$(ostrobar location setAtHome true | grep -c "there's no home yet")" 1

echo "== a keyring that stays locked, and none"
touch "$TEST_DIR/locked"; cp "$CONFIG" "$TEST_DIR/config-before"; expect "with a locked keyring, 'location setHome' says that nothing's changed" "$(ostrobar location setHome Hemligt 5 5)" "ostrobar: the keyring wasn't unlocked: nothing's changed"; expect "it isn't written out instead" "$(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" same; expect_none "nor in any other file of the bar's" Hemligt <(echo Hemligt) "$TEST_DIR/config" "$TEST_DIR/state"
rm "$TEST_DIR/locked"; touch "$TEST_DIR/no-keyring"; expect "one that isn't running, with a place in it" "$(ostrobar location setHome Hemligt 5 5) $(cmp "$CONFIG" "$TEST_DIR/config-before" && echo same)" "ostrobar: the keyring your places are in isn't running: nothing's changed same"
cp "$TEST_DIR/first-config" "$CONFIG"; sleep 1.2; expect "without a keyring, 'location setHome' says that the home is kept as text" "$(ostrobar location setHome Hemma 5 5)" "kept in config.json as text: there's no keyring"; sleep 0.5; expect "without a keyring, the home is written as text in the config" "$(config_value home)" '{"name": "Hemma", "lat": 5, "lon": 5}'; rm "$TEST_DIR/no-keyring"

echo "== in the settings, with the keyboard"
ostrobar settings section units; sleep 0.8; screenshot Virtual-1 units; expect "the units page starts at the temperature, in Celsius" "$(move_focus_to Temperature $TAB)" "toggle button: Temperature: Celsius (°C) *"; press_key $SPACE $DOWN $ENTER; sleep 0.8; expect "choosing Fahrenheit is written in the config" "$(config_value units)" '{"temperature": "fahrenheit"}'; press_key $ESC $ESC
ostrobar settings section privacy; sleep 0.8; screenshot Virtual-1 privacy
move_focus_to "Move them" $TAB >/dev/null; press_key $SPACE; sleep 1.2; expect "the keyboard's on what's there now" "$(focused)" "label: Your places are saved in your keyring, encrypted."; expect "into the keyring" "$(config_value home) $(saved_secret home | grep -c Hemma)" '"keyring" 1'; screenshot Virtual-1 privacy-keyring
expect "the settings are still open after the places were moved" "$(ostrobar bar pills | grep -c '"open":"full"')" 1; move_focus_to "place: " $TAB >/dev/null; echo "     $(focused)"; press_key $SPACE $DOWN $ENTER; sleep 1.2; expect "choosing the home as the bar's place is written in the config" "$(config_value location)" '"home"'
expect_none "the bar's log has no place, name or position" 'Hemma|Storgatan|10\.12' <(printf '%s\n' Hemma 'Storgatan 1' 10.1234567) "$BAR_LOG"
move_focus_to "^button: Forget" $TAB >/dev/null; press_key $SPACE; sleep 0.4; expect "it asks, on what changes nothing" "$(focused)" "button: Forget everything? This can't be undone. Keep it"; screenshot Virtual-1 privacy-ask; press_key $SPACE; sleep 0.4; expect "'Keep it' leaves the home in the keyring, with the keyboard back on Forget everything" "$(focused | grep -c 'Forget everything') $(ls "$TEST_DIR/keyring")" "1 home"
touch "$TEST_DIR/locked"; press_key $SPACE; move_focus_to "Yes" $TAB >/dev/null; press_key $SPACE; sleep 1.2; screenshot Virtual-1 privacy-locked; expect "the keyboard's still there" "$(focused | grep -c 'button: Forget everything')" 1; expect "locked: it stays, and the config says so" "$(ls "$TEST_DIR/keyring") $(config_value home)" 'home "keyring"'; rm "$TEST_DIR/locked"
move_focus_to "^button: Forget" $TAB >/dev/null; press_key $SPACE; move_focus_to "Yes" $TAB >/dev/null; press_key $SPACE; sleep 1.2; screenshot Virtual-1 privacy-forgotten
expect "Forget everything empties the keyring and removes both places from the config" "$(ls "$TEST_DIR/keyring" | wc -l) $(config_value home) $(config_value location)" "0 null null"; expect_none "nowhere else either" 'Hemma|Storgatan|10\.12' <(printf '%s\n' Hemma 'Storgatan 1' 10.1234567) "$TEST_DIR/config" "$TEST_DIR/state"
expect "the bar's where it comes from" "$(ostrobar location get)" "Stockholm 59.33 18.07"
finish 'weather: SMHI: curl: \(6\) no'
