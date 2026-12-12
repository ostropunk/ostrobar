#!/usr/bin/env python3
"""Every theme's icons count as glyphs on a side bar (elements/Glyph.qml isGlyph): a pill there shows
its glyphs alone, so an icon that doesn't count (⏻ once, U+23FB) leaves the pill its first letter.
The ranges are read from isGlyph itself.
    python3 tests/themeglyphs_test.py      (exit 1 on a find)
"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "elements", "scripts"))
import needs  # noqa: E402  (the bar's JSON reader)

src = open(os.path.join(ROOT, "elements", "Glyph.qml"), encoding="utf-8").read()
line = next(l for l in src.splitlines() if "function isGlyph" in l)
pairs = [(int(a, 16), int(b, 16)) for a, b in re.findall(r"o >= (0x[0-9A-Fa-f]+) && o <= (0x[0-9A-Fa-f]+)", line)]
opens = [int(a, 16) for a in re.findall(r"\|\| o >= (0x[0-9A-Fa-f]+)(?! &&)", line)]
if not pairs:
    sys.exit("elements/Glyph.qml: no ranges found in isGlyph")


def glyph(c):
    o = ord(c)
    return c.isspace() or any(a <= o <= b for a, b in pairs) or any(o >= a for a in opens)


bad = []
for path in sorted(glob.glob(os.path.join(ROOT, "themes", "**", "*.json"), recursive=True)):
    icons = needs.loads(open(path, encoding="utf-8").read()).get("icons") or {}
    for name, v in icons.items():
        for c in v if isinstance(v, str) else "".join(map(str, v)):
            if not glyph(c):
                bad.append(f"{os.path.relpath(path, ROOT)}: icon \"{name}\" has {c} (U+{ord(c):04X}), not a glyph to isGlyph")
for b in bad:
    print(b)
print("theme icons: all glyphs" if not bad else f"{len(bad)} not glyphs")
sys.exit(1 if bad else 0)
