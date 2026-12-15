#!/usr/bin/env bash
# What waits for a card to close waits for the card, not a guessed time (CardPill.whenGone,
# whenOffScreen): with a slow look (config "look": { "animation": 2500 }), a screenshot started from the
# capture card doesn't show the card, and ⚙'s card turns into All settings and is the card again the
# next time. Where the bar runs (the VM), with capture and settings on the bar, hyprshot, grim and
# python-pillow (else: skipped). config.json put back, the test's screenshot deleted.
#     tests/cardgone_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
pills=$(ipc bar pills 2>/dev/null)
for t in capture settings; do grep -q "\"$t\"" <<<"$pills" || { echo "skip: no $t on the bar"; exit 0; }; done
for c in hyprshot grim; do command -v $c >/dev/null || { echo "skip: no $c"; exit 0; }; done
python3 -I -c 'import PIL' 2>/dev/null || { echo "skip: no python-pillow"; exit 0; }
C="${XDG_CONFIG_HOME:-$HOME/.config}/ostrobar/config.json"; keep=$(mktemp); cp "$C" "$keep"
last="${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar/last-shot"; was_last=$(cat "$last" 2>/dev/null)
tmp=$(mktemp -d); shot=""
nav_off() { [ "$(ipc bar nav)" = off ] || ipc bar nav >/dev/null; }    # (it toggles)
put_back() {
    nav_off; ipc settings close >/dev/null; cat "$keep" > "$C"
    [ -n "$shot" ] && rm -f "$shot"
    [ -n "$was_last" ] && echo "$was_last" > "$last"
    rm -rf "$keep" "$tmp"; rest
}
trap put_back EXIT
bad=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
say() { python3 -I "$SHELL_DIR/elements/scripts/language.py" say "$1"; }
# the open card of <type>: "x y width height" ("" while closed)
card() { ipc bar pills | python3 -I -c '
import json, sys
for p in json.load(sys.stdin):
    if p["type"] == sys.argv[1] and p.get("open"):
        o = p["open"]; print(*(int(o[k]) for k in ("x", "y", "width", "height"))); break' "$1"; }

python3 - "$C" <<'PY'
import json, re, sys
p = sys.argv[1]; d = json.loads(re.sub(r"^\s*//.*$", "", open(p).read(), flags=re.M) or "{}")
d["look"] = {**d.get("look", {}), "animation": 2500}
open(p, "w").write(json.dumps(d, indent=4, ensure_ascii=False) + "\n")
PY
sleep 3; rest; lines=$(log_lines)
settled() { sleep 3.5; }                  # (the slow card, opened or closed)

# ── the screenshot ──
grim -o "$(main_screen)" "$tmp/empty.png"
nav_off; ipc bar navTo capture >/dev/null; ipc bar navKey enter >/dev/null; settled
read -r x y w h < <(card capture) || true
check "the capture card opens" '[ -n "${h:-}" ]'
grim -o "$(main_screen)" "$tmp/open.png"
navto "$(say capture.screenshot): $(say capture.screen)" && ipc bar navKey enter >/dev/null
for _ in $(seq 1 40); do sleep 0.25; shot=$(cat "$last" 2>/dev/null); [ "$shot" != "$was_last" ] && [ -s "$shot" ] && break; shot=""; done
check "a screenshot is taken" '[ -n "$shot" ]'
# how much of the card's place (less its top tenth, the bar) differs from the empty screen, in %
differs() { python3 -I - "$tmp/empty.png" "$1" "$x" "$y" "$w" "$h" <<'PY'
import sys
from PIL import Image, ImageChops
a, b = (Image.open(f).convert("L") for f in sys.argv[1:3])
x, y, w, h = map(int, sys.argv[3:])
box = (x, y + h // 10, x + w, y + h)
d = ImageChops.difference(a.crop(box), b.crop(box)).point(lambda v: 255 if v > 12 else 0)
print(round(100 * d.histogram()[255] / (d.width * d.height)))
PY
}
if [ -n "$shot" ] && [ -n "${h:-}" ]; then
    echo "     the card's place, different from the empty screen: open $(differs "$tmp/open.png") %, in the screenshot $(differs "$shot") %"
    check "(the open card is told from the empty screen)" '[ "$(differs "$tmp/open.png")" -ge 20 ]'
    check "the card isn't in the screenshot" '[ "$(differs "$shot")" -le 2 ]'
fi
nav_off; settled

# ── ⚙: the card, All settings, the card ──
# what ⚙ shows: "card" (the open card), "panel" (All settings: pinned, no card of its box), "closed"
shows() { ipc bar pills | python3 -I -c '
import json, sys
p = next(p for p in json.load(sys.stdin) if p["type"] == "settings")
print("card" if p.get("open") else "panel" if p.get("pinned") else "closed")'; }
check_shows() { local s; s=$(shows); check "$1 ($s)" "[ $s = $2 ]"; }
opened() { nav_off; ipc bar navTo settings >/dev/null; ipc bar navKey enter >/dev/null; settled; }
opened; check_shows "⚙ opens its card" card
ipc settings open >/dev/null; settled; settled; check_shows "it turns into All settings" panel
nav_off; ipc settings close >/dev/null; settled; check_shows "All settings closes" closed
opened; check_shows "the next time it's the card again" card
nav_off

w=$(warnings_since "$lines" | grep -i "CardPill\|SettingsPill\|Capture\|TypeError\|ReferenceError")
check "no errors${w:+: $w}" '[ -z "$w" ]'
exit $bad
