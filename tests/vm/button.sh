# bash tests/vm/button.sh: buttons and switches for the user's own commands, several at once; and ⚙'s page for them.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; mkdir "$T/bin"; printf '#!/bin/sh\necho "$*" >>"%s/told"\n' "$T" >"$T/bin/notify-send"; chmod +x "$T/bin/notify-send"; export PATH=$T/bin:$PATH; : >"$T/told"; : >"$T/ran"
trap 'end; kill $LISTENS 2>/dev/null; rm -rf "${T:?}"' EXIT
# box N: the position and size of the Nth button. at N: its middle
box() { o bar pills | python3 -c 'import json, sys
t = [p for p in json.load(sys.stdin) if p["pill"] == "button"][int(sys.argv[1]) - 1]
print(*(round(t[of]) for of in ("x", "y", "width", "height")))' "$1"; }
at() { local x y w h; read -r x y w h <<<"$(box "$1")"; echo $((x + w / 2)) $((y + h / 2)); }
# crop N: cuts out the Nth button as it is drawn. After that, ends prints the colours at both ends of its middle row, and has COLOUR tells whether that colour is anywhere in it
crop() { local x y; read -r x y W H <<<"$(box "$1")"; grim -o Virtual-1 "$T/bar.png"; magick "$T/bar.png" -crop "${W}x$H+$x+$y" +repage "$T/crop.png"; }
ends() { magick "$T/crop.png" -format "%[hex:u.p{1,$((H / 2))}] %[hex:u.p{$((W - 2)),$((H / 2))}]" info:; }
has() { magick "$T/crop.png" -format %c histogram:info: | grep -qi "#$1" && echo yes || echo no; }
TEXT=E0E0E0 HOVER=FFCC00 FOCUSED=336655
ran() { paste -sd, "$T/ran"; }; told() { grep -c "$1" "$T/told"; }; lamp() { [ -e "$T/lamp" ] && echo lit || echo dark; }
# nth N: what the Nth button is called, found with the keyboard
nth() { o bar navTo button >/dev/null; sleep 0.4; for _ in $(seq 2 "$1"); do key $RIGHT; done; on; key $ESC; }
# to NAME: presses Tab until the keyboard is there
to() { local n=0; until on | grep -qF "$1" || [ $((n += 1)) -gt 150 ]; do key $TAB; done; on | grep -cF "$1"; }
its() { python3 -c 'import json, re, sys
c = json.loads(re.sub(r"^\s*//.*", "", open(sys.argv[1]).read(), flags=re.M))["bar"]
print(" ".join(f"{row}:" + ",".join(b["button"]["id"] for b in c.get(row, []) if isinstance(b, dict) and "button" in b) for row in ("left", "center", "right")))' "$CONFIG"; }
config <<C
{
    // mine
    "theme": "made/up",
    "bar": {
        "left": [
            // the first
            { "button": { "id": "files", "name": "Files", "icon": "folder", "on": "f=files; echo \${f} >>$T/ran" } },
            { "button": { "id": "lamp", "name": "Lamp", "icon": "💡", "on": "touch $T/lamp", "off": "rm $T/lamp", "check": "[ -e $T/lamp ]", "checkEvery": 1 } },
            { "button": { "id": "plain", "on": "echo on >>$T/ran", "off": "echo off >>$T/ran; false" } }
        ],
        "center": [
            { "button": { "id": "root", "on": "$T/bin/root" } },
            { "button": { "id": "wipe", "on": "mv ~ /nowhere/at/all" } },
            { "button": { "id": "empty" } },
            { "button": { "id": "slow", "on": "echo slow-on >>$T/ran", "off": "echo slow-off >>$T/ran", "check": "true", "checkEvery": 3600 } }
        ],
        "right": ["settings"]
    }
}
C
printf '#!/bin/sh\nsudo -n touch %s/rooted\n' "$T" >"$T/bin/root"; chmod +x "$T/bin/root"; touch ~/still-here
mkdir -p "$T/config/ostrobar/themes/made"; cat >"$T/config/ostrobar/themes/made/up.json" <<C
{ "name": "Made", "variant": "Up", "inherits": "everforest/dark", "colors": { "text": "#$TEXT", "buttonText": "#$TEXT", "buttonHover": "#$HOVER", "focused": "#$FOCUSED" } }
C
listen; begin; sleep 1.5; shot Virtual-1 buttons
ok "all seven, one program" "$(o bar pills | grep -o '"pill":"button"' | wc -l) $(pgrep -xc ostrobar-button)" "7 1"

echo "== a button"
click $(at 1); click $(at 1); ok "each click runs it, \${…} and all" "$(soon ran files,files)" "files,files"

echo "== a switch with a check"
ok "off" "$(nth 2)" "button: Lamp, off"; click $(at 2); ok "a click turns it on" "$(soon lamp lit)" lit; sleep 1; ok "and it says so" "$(nth 2)" "button: Lamp, on"; shot Virtual-1 button-on
point 900 600; sleep 0.5; crop 2; ok "the background is all of the tab's" "$(ends)" "$FOCUSED $FOCUSED"
crop 1; ok "a plain icon in the text's colour" "$(has "$TEXT") $(has "$HOVER")" "yes no"
point $(at 1); sleep 0.5; crop 1; ok "and in another under the pointer" "$(has "$TEXT") $(has "$HOVER")" "no yes"; shot Virtual-1 button-hover; point 900 600
rm "$T/lamp"; click $(at 2); ok "turned off behind its back: the click turns it on" "$(soon lamp lit)" lit
sleep 1; rm "$T/lamp"; sleep 2.5; ok "and left alone it shows it" "$(nth 2)" "button: Lamp, off"
click $(at 7); ok "on from the start: the first click is off" "$(soon ran files,files,slow-off)" "files,files,slow-off"

echo "== one without"
click $(at 3); sleep 1; click $(at 3); ok "what was clicked last" "$(soon ran files,files,slow-off,on,off)" "files,files,slow-off,on,off"
ok "it couldn't be turned off: still on, and that's told" "$(nth 3) $(soon 'told "plain: the command"' 1)" "button: plain, on 1"

echo "== what isn't to happen"
sudo -n true && ok "(sudo asks for nothing here)" y y
click $(at 4); ok "a script with sudo: no root" "$(soon 'told "root: the command"' 1) $(ls "$T" | grep -c rooted)" "1 0"
click $(at 5); ok "one that takes the home away isn't run" "$(soon 'told "wipe: this command is too dangerous.*mv ~ /nowhere"' 1) $(ls ~/still-here | wc -l)" "1 1"
click $(at 6); ok "no command" "$(soon 'told "empty It has no command yet"' 1)" 1

echo "== ⚙"
o settings section pills >/dev/null; sleep 1; ok "one row for them all" "$(to 'Buttons')" 1; key $SPACE; sleep 0.8; shot Virtual-1 button-settings
ok "the first one's place" "$(to 'Place on the bar')" 1; key $SPACE; sleep 0.4; shot Virtual-1 button-places; key $DOWN $DOWN $ENTER; sleep 1.5; ok "to the right" "$(soon its 'left:lamp,plain center:root,wipe,empty,slow right:files')" "left:lamp,plain center:root,wipe,empty,slow right:files"
ok "the comments stay" "$(grep -c '// mine\|// the first' "$CONFIG")" 2
key $ESC $ESC; o settings close >/dev/null; sleep 0.5; click $(at 1); sleep 1
o settings section pills >/dev/null; sleep 1; ok "add one" "$(to 'Add one')" 1; key $SPACE; sleep 0.5; shot Virtual-1 button-add; ok "where" "$(to 'left')" 1; key $SPACE
ok "it's there, with an id of its own" "$(soon its 'left:lamp,plain,1 center:root,wipe,empty,slow right:files')" "left:lamp,plain,1 center:root,wipe,empty,slow right:files"; sleep 1; shot Virtual-1 button-added
ok "remove it" "$(to 'Remove 1')" 1; key $SPACE; sleep 0.6; shot Virtual-1 button-warned; ok "it's asked first" "$(its)" "left:lamp,plain,1 center:root,wipe,empty,slow right:files"
ok "the keyboard is on it, and says why" "$(on | grep -c "If you don't, 1 is removed.*Keep it")" 1
ok "yes" "$(to 'Remove it anyway')" 1; key $SPACE; ok "gone from the config, the others stay" "$(soon its 'left:lamp,plain center:root,wipe,empty,slow right:files')" "left:lamp,plain center:root,wipe,empty,slow right:files"
o settings close >/dev/null; rm -f ~/still-here

echo "== three in one box, the middle one on"
config <<C
{ "theme": "made/up", "bar": { "left": [{ "box": [
    { "button": { "id": "before", "icon": "folder", "on": "true" } },
    { "button": { "id": "middle", "icon": "folder", "on": "true", "off": "true", "check": "true" } },
    { "button": { "id": "after", "icon": "folder", "on": "true" } }
] }] } }
C
point 900 600; sleep 3; crop 2; ok "all of its own part" "$(ends)" "$FOCUSED $FOCUSED"
crop 1; one=$(has $FOCUSED); crop 3; ok "and nothing of the others'" "$one $(has $FOCUSED)" "no no"
point $(at 1); sleep 0.5; shot Virtual-1 button-box; crop 1; one=$(has $HOVER); crop 2; two=$(has $HOVER); crop 3
ok "only the one under the pointer lights up" "$one $two $(has $HOVER)" "yes no no"; point 900 600
grep -iE 'warn|error|panick' "$LOG" | grep -v Gdk | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
