# bash tests/vm/launcher.sh: the launcher: its field hovered and typed in, apps, maths, the web, symbols, the clipboard. The
# browser and the terminal are stand-ins; qalc, wl-copy and cliphist are real, cliphist with a history of its own.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
# The test types with a US keyboard.
layout() { timeout 5 hyprctl eval "hl.config({input={kb_layout=\"$1\"}})" >/dev/null; sleep 0.3; }
WAS=$(hyprctl getoption input:kb_layout -j | python3 -c 'import json, sys; print(json.load(sys.stdin)["str"])'); layout us
trap 'end; layout "$WAS"; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
BACKSPACE=14 DELETE=111 PAGEDOWN=109
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
types() { timeout 10 ydotool type --key-delay 25 --key-hold 10 -- "$1" >/dev/null; sleep "${2:-0.5}"; }
did() { soon "cat $T/did 2>/dev/null" "$1"; rm -f "$T/did"; }
at() { o bar pills | python3 -c 'import json, sys; one = next(p for p in json.load(sys.stdin) if p["pill"] == "launcher"); print(round(one["x"] + one["width"] / 2))'; }
shown() { soon "open" "$1"; }
kept() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2]))' "$(find "$T/state" -name launcher.json)" "$1"; }
mkdir -p "$T/bin" "$T/data/applications"; export PATH=$T/bin:$PATH XDG_DATA_HOME=$T/data CLIPHIST_DB_PATH=$T/clips.db TERMINAL=standin
for one in xdg-open zebra-top standin; do printf '#!/bin/sh\necho "%s $*" >"%s/did"\n' $one "$T" >"$T/bin/$one"; chmod +x "$T/bin/$one"; done
app() { printf '[Desktop Entry]\nType=Application\nName=%s\nGenericName=%s\nExec=%s\nTerminal=%s\n%s\n' "$2" "$3" "$4" "$5" "$6" >"$T/data/applications/$1.desktop"; }
app zebra "Zebra One" "Striped" "sh -c \"echo zebra >$T/did\" %U" false
app zebratwo "Zebra Two" "Striped" "zebra-top %f --all" true
app zebrahidden "Zebra Hidden" "" "true" false "NoDisplay=true"
printf 'first words' | cliphist store; printf 'aX9!kd83Lm2q' | cliphist store; printf 'second line\nand more' | cliphist store
python3 - <<'P' | cliphist store
import struct, sys, zlib
part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
rows = b"".join(b"\0" + b"\xff\xb0\0" * 320 for _ in range(200))
sys.stdout.buffer.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 320, 200, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b""))
P
config <<<'{ "bar": { "left": ["clock"], "center": ["launcher"], "right": ["workspaces"] }, "hoverPeek": true }'
listen; begin; sleep 1; X=$(at)

echo "== hovered"
point $X 12; ok "a field" "$(shown '"open":"peek"')" '"open":"peek"'; sleep 0.4; shot Virtual-1 launcher-peek
types zebra; ok "typed in, all of it opens" "$(open)" '"open":"full"'; sleep 0.5; shot Virtual-1 launcher-apps
key $ENTER; ok "Enter starts the first" "$(did zebra)" zebra; ok "and it closes" "$(shown '')" ''
ok "it's counted" "$(soon 'kept launches' "{'zebra': 1}")" "{'zebra': 1}"
point 600 600; sleep 0.8; point $X 12; shown '"open":"peek"' >/dev/null; sleep 0.4; key $ENTER; ok "Enter with nothing typed: the one started most" "$(did zebra)" zebra; ok "and it closes" "$(shown '')" ''
point 600 600; sleep 0.8; point $X 12; shown '"open":"peek"' >/dev/null; sleep 0.4; key $ESC; ok "Esc closes the field" "$(open)" ""
point 600 600; sleep 0.8; point $X 12; shown '"open":"peek"' >/dev/null; point 600 600; ok "left empty, it closes" "$(shown '')" ""

echo "== apps"
o launcher toggle; ok "the command opens it" "$(shown '"open":"full"')" '"open":"full"'; sleep 0.4
announced >/dev/null; types zebra; key $DOWN; ok "↓ says the next" "$(announced | grep -o 'Zebra Two, Striped$')" "Zebra Two, Striped"
key $ENTER; ok "one for the terminal" "$(did 'standin -e zebra-top --all')" "standin -e zebra-top --all"
app zebranew "Zebra Aaa" "" "sh -c \"echo new >$T/did\"" false
o launcher toggle; sleep 0.5; types "zebra aa"; key $ENTER; ok "one installed since" "$(did new)" new
o launcher toggle; sleep 0.5; types "zebra hid"; key $ENTER; ok "a hidden one isn't there: a search" "$(did 'xdg-open https://duckduckgo.com/?q=zebra%20hid')" 'xdg-open https://duckduckgo.com/?q=zebra%20hid'

echo "== maths and the web"
o launcher search "6 * 7" ; sleep 1.5; shot Virtual-1 launcher-maths; key $ENTER; ok "the answer is copied" "$(soon 'wl-paste -n' 42)" 42
o launcher toggle; sleep 0.4; announced >/dev/null; types "6*7" 1; types "+1" 1; ok "each new answer is said" "$(announced | grep -o '= 4[23]' | paste -sd' ')" "= 42 = 43"; key $ESC
o launcher toggle; sleep 0.4; types "svt.se/a"; key $ENTER; ok "a website" "$(did 'xdg-open https://svt.se/a')" "xdg-open https://svt.se/a"

echo "== symbols"
o launcher mode emoji; sleep 2; shot Virtual-1 launcher-emoji
announced >/dev/null; types "red heart" 0.8; ok "its name is said once" "$(announced | tr ";" "\n" | tail -1)" "red heart"; key $ENTER; ok "one by its name" "$(soon 'wl-paste -n' '❤️')" '❤️'
ok "remembered" "$(soon 'kept recent' "['❤️']")" "['❤️']"
o launcher toggle; sleep 0.5; types ":grinning face" 1; shot Virtual-1 launcher-colon; key $DOWN $RIGHT $LEFT $ENTER; ok "':' goes to emoji, and the arrows among them" "$(soon 'wl-paste -n' '😀')" '😀'
o launcher mode emoji; sleep 0.8; key $ENTER; ok "the last copied is first" "$(soon 'wl-paste -n' '😀')" '😀'
o launcher mode symbols; sleep 0.5; key $TAB; types whatever 0.6; shot Virtual-1 launcher-kaomoji; key $ENTER; ok "Tab goes to kaomoji" "$(soon "wl-paste -n | grep -c '▽'" 1)" 1

echo "== the clipboard"
o launcher mode clipboard; sleep 1.5; shot Virtual-1 launcher-clipboard
ok "its pictures are made" "$(ls "$XDG_RUNTIME_DIR/ostrobar/launcher" | wc -l)" 1
announced >/dev/null; key $DOWN $DOWN; ok "a password isn't said, only that there's one" "$(announced | grep -o 'aX9\|hidden: looks like a password')" "hidden: looks like a password"
key $ESC; ok "and deleted when it closes" "$(soon 'ls "$XDG_RUNTIME_DIR/ostrobar/launcher" 2>/dev/null | wc -l' 0)" 0
o launcher mode clipboard; sleep 0.8; types aX9 0.4; shot Virtual-1 launcher-nothing; key $ESC
o launcher mode clipboard; sleep 0.8; types "more second"; key $ENTER; ok "one copied back" "$(soon 'wl-paste -n' $'second line\nand more')" $'second line\nand more'
o launcher mode clipboard; sleep 0.8; key $DOWN $DOWN; key $SHIFT+$DELETE; sleep 0.6; ok "Shift+Delete takes one out" "$(cliphist list | grep -c aX9)" 0
ok "and it stays open" "$(open)" '"open":"full"'; key $ENTER; ok "on the next one" "$(soon 'wl-paste -n' 'first words')" 'first words'

echo "== clicks"
click $X 12 0xC1; sleep 0.5; ok "the right button: all of it" "$(open)" '"open":"full"'; click $X 12 0xC1; ok "and away" "$(shown '')" ""
click $X 12; sleep 0.6; types zebra; click $X 190; ok "a row" "$(did zebra)" zebra
o launcher mode nothing >/dev/null; ok "no such tab" "$?" 1
sleep 0.5; ok "nothing's wrong in the log" "$(grep -ac 'WARN\|ERROR\|panicked\|CRITICAL' "$LOG")" 0; grep -a 'WARN\|ERROR\|panicked\|CRITICAL' "$LOG" | head -5
echo "$BAD failed"
