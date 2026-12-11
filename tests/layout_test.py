#!/usr/bin/env python3
"""layout_test.py: the bar's layout rules, checked in the code (no bar needed):

  1. A pill's tab draws its text and icons with Glyph (elements/Glyph.qml: sized by what it draws),
     not a plain Text (sized by its advance: a Nerd Font icon reaching past it, a letter's side
     bearing, made a pill's room uneven). MarqueeText, Image, … are fine.
  3. A pill's tab lays its parts out with TabRow (elements/TabRow.qml), not a plain Row: TabRow is a
     row on a top or bottom bar and stacks them on a side bar, so the pill reads upright there.
  2. Nothing is placed beside a box's tabs by hand (box.headerLeft / headerRight): CardHeading (a
     card's title) and CardHeaderRow (its buttons, or its own tabs) put it in one place on every card.
  4. A theme size (Theme.px, Theme.space, Theme.fs) is compared only with a size (a width, height,
     x, y …): a percentage or a count against one changes its meaning with the look's scale.
  5. The bar's room (Bar.qml's leftEnd, rightStart, need) is counted in theme sizes, no bare margin.

    python3 tests/layout_test.py      (exit 1 on a failure, listing each with file:line)

tests/padding.py checks the result on screen (each pill's room, from the pixels);
tests/glyphs.sh that Qt measures text as it draws it (icons, fallback fonts, scripts, emoji)."""
import glob, os, re, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
# (the files that may: the box itself, and the two elements that place things beside its tabs)
HEADER_OK = {"elements/PillBox.qml", "elements/CardHeading.qml", "elements/CardHeaderRow.qml"}


def block(src, start):
    """The text of the { … } (or [ … ]) block that opens at or after `start`."""
    i = min(x for x in (src.find("{", start), src.find("[", start)) if x >= 0)
    depth = 0
    for k in range(i, len(src)):
        depth += {"{": 1, "[": 1, "}": -1, "]": -1}.get(src[k], 0)
        if depth == 0:
            return src[start:k + 1]
    return src[start:]


def line_of(src, pos):
    return src.count("\n", 0, pos) + 1


bad = []
files = sorted(glob.glob(os.path.join(ROOT, "pills", "*", "*.qml")) + glob.glob(os.path.join(ROOT, "elements", "*.qml")))
for path in files:
    rel = os.path.relpath(path, ROOT)
    src = open(path, encoding="utf-8").read()
    # 1. tabs: `tab:` blocks of pills, and ButtonPill's own content row
    starts = [m.start() for m in re.finditer(r"\n\s*tab:\s*[A-Z\[]", src)]
    if rel == "elements/ButtonPill.qml":
        starts.append(src.index("id: row") - 40)
    for st in starts:
        b = block(src, st)
        for m in re.finditer(r"(?<![\w.])Text\s*\{", b):
            bad.append(f"{rel}:{line_of(src, st + m.start())}: a plain Text in a pill's tab: use Glyph")
        # 3. a plain Row in a tab (TabRow's own file, and ButtonPill's slot, aside)
        for m in re.finditer(r"(?<![\w.])Row\s*\{", b):
            bad.append(f"{rel}:{line_of(src, st + m.start())}: a plain Row in a pill's tab: use TabRow (it stacks on a side bar)")
    # 2. beside the tabs by hand
    if rel not in HEADER_OK:
        for m in re.finditer(r"header(Left|Right)", src):
            bad.append(f"{rel}:{line_of(src, m.start())}: placed beside the box's tabs by hand: use CardHeading / CardHeaderRow")
    # 4. a theme size (Theme.px/space/fs, which grow with the look's scale) compared only with a size:
    #    a CPU % against Theme.px(50) turned yellow at another percentage on every other scale
    for m in re.finditer(r"([\w.?]+)\s*[<>]=?\s*Theme\.(?:px|space|fs)\(|Theme\.(?:px|space|fs)\([^)]*\)\s*[<>]=?\s*([\w.?]+)", src):
        other = m.group(1) or m.group(2)
        if not re.search(r"width|height|(?<![a-z])[xy]$|size|margin|room|dist|^d[xy]$", other, re.I):
            bad.append(f"{rel}:{line_of(src, m.start())}: {other} compared with a theme size (it moves with the scale): compare it with a plain number")

# 5. the bar's room (Bar.qml: where the rows end, what they need) in theme sizes: a bare margin there
#    (10, 20) was the real one only at scale 100, so giveWay's steps came late on a bigger look
with open(os.path.join(ROOT, "Bar.qml")) as f:
    bar = f.read()
for m in re.finditer(r"readonly property real (leftEnd|rightStart|need):([^\n]*)", bar):
    for n in re.finditer(r"(?<![\w.(*])[-+]?\s*\b(\d+(?:\.\d+)?)\b(?!\s*\*)", m.group(2)):
        if float(n.group(1)) != 0:
            bad.append(f"Bar.qml:{line_of(bar, m.start())}: {m.group(1)} adds a bare {n.group(1)}: use Theme.px / Theme.space (it moves with the scale)")

for b in bad:
    print("FAIL", b)
print(f"{len(files)} files: " + ("all fine" if not bad else f"{len(bad)} failures"))
sys.exit(1 if bad else 0)
