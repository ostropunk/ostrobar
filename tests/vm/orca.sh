# bash tests/vm/orca.sh: what Orca says as the bar is driven by the keyboard. Read it: it's for ears, not for a count.
. "$(dirname "$0")/probe.sh"; trap 'end; pkill -x orca; rm -rf "${T:?}"' EXIT
command -v orca >/dev/null || { echo "Orca isn't installed"; exit 1; }
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
mkdir -p "$T/config/ostrobar/pills"; cp -r "$(dirname "$0")"/{recorded,simple,grid} "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$REPO/recordings/trial
config <<<'{ "keyboardStart": "left", "keyboardPeek": false, "bar": { "left": ["example", { "recorded": { "play": "list" } }, { "recorded": { "play": "drawing" } }, { "recorded": { "play": "fields" } }, "grid", "simple", "nopill"] } }'
begin; point 600 600; pkill -x orca; sleep 0.5; setsid orca --debug-file "$T/orca" >/dev/null 2>&1 & sleep 7
say() { sleep "${1:-0.9}"; grep -E "SPEECH OUTPUT" "$T/orca" | tail -n +$((SAID + 1)) | sed -E "s/^.*SPEECH OUTPUT: //; s/^/      /"; SAID=$(grep -cE "SPEECH OUTPUT" "$T/orca"); }
SAID=$(grep -cE "SPEECH OUTPUT" "$T/orca")
k() { echo "$1"; shift; for c in "$@"; do ydotool key $c:1 $c:0; sleep 0.1; done; say; }
echo "Super+B"; "$BIN" bar nav; say
k "→ the list" 106; k "↓ into it" 108; k "↓" 108; k "↑ ↑ the buttons" 103 103; k "→" 106; k "Esc" 1
k "→ the drawing" 106; k "↓ into it" 108; k "↓" 108; k "Esc" 1
k "→ the fields" 106; k "↓ into it" 108; echo "typing"; wtype 'ab'; say; k "↓ the password" 108; wtype 's3cr3t'; say; k "↓ the time" 108; k "↓ the drop-down" 108; k "↓ the switch" 108; k "Space" 57; k "↓ the slider" 108; k "→" 106; k "Esc" 1
k "→ the month" 106; k "↓ into it" 108; k "↓ a day" 108; k "→" 106; k "↓ ↓ the note" 108 108 108; k "Esc" 1
k "→ the simple one" 106; k "↓ into it" 108; k "Esc" 1; k "→ what's wrong" 106; k "↓ into it" 108; k "Esc Esc" 1 1
echo "the password in what's said: $(grep SPEECH "$T/orca" | grep -c s3cr3t)"
