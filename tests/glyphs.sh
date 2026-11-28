#!/bin/bash
# glyphs.sh: does text sized by what it draws (elements/InkText, Glyph) come out right? A test window
# (tests/glyphs/shell.qml) draws icons (in the font and from a fallback one), digits, letters
# with marks, Japanese, Arabic, an emoji and icons with words, in the bar's font and in plain
# monospace; for each line the drawn ink must start where InkText starts (± 1 px) and be as wide as it
# says (± 2 px: an emoji's bitmap is scaled). Exit 1 on a failure. Needs grim, magick; run where the
# bar runs (the test VM). GLYPHS_FONTS="A,B" tries other fonts.
. "$(dirname "$0")/lib.sh"
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$(mktemp -d)
DIR="$OUT/window"; mkdir "$DIR"
cp "$HERE/glyphs/shell.qml" "$HERE/../elements/InkText.qml" "$DIR/"
hyprctl eval "hl.exec_cmd(\"GLYPHS_FONTS='${GLYPHS_FONTS:-}' qs -p $DIR\")" >/dev/null 2>&1
sleep 4
PID=$(pgrep -f "qs -p $DIR\$")
qs log -p "$DIR" | sed -n 's/.*GLYPH //p' > "$OUT/lines.json"
N=$(wc -l < "$OUT/lines.json")
grim -g "0,0 400x$((28 * N))" "$OUT/shot.png"
[ -n "$PID" ] && kill "$PID"
python3 -I - "$OUT/shot.png" "$OUT/lines.json" <<'PY'
import json, subprocess, sys
png, lines = sys.argv[1], sorted((json.loads(l) for l in open(sys.argv[2])), key=lambda r: r["i"])
w = 400
raw = subprocess.run(["magick", png, "-depth", "8", "rgb:-"], capture_output=True).stdout
h = len(raw) // (w * 3)
bad = 0
for r in lines:
    y0 = r["i"] * 28
    cols = [x for x in range(w) if any(sum(raw[(y * w + x) * 3:(y * w + x) * 3 + 3]) > 60 for y in range(y0, min(h, y0 + 28)))]
    if not cols:
        print(f"FAIL {r['font']:16} {r['text']:22} nothing drawn"); bad += 1; continue
    start, width = cols[0] - 100, cols[-1] - cols[0] + 1
    ok = abs(start) <= 1 and abs(width - r["width"]) <= 2
    bad += not ok
    print(f"{'ok  ' if ok else 'FAIL'} {r['font']:16} {r['text']:22} drawn from {start:+d}, {width} px; InkText says 0, {r['width']:.0f} px")
print(f"{len(lines)} lines" + ("" if not bad else f", {bad} failures"))
sys.exit(1 if bad else 0)
PY
RC=$?
rm -rf "$OUT"
exit $RC
