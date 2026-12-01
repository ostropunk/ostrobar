#!/usr/bin/env python3
"""The rows of a list with gaps between them use RowArea (elements/RowArea.qml), not a MouseArea that
fills the row: that one leaves the gaps to the list, and moving down it the pointer switched hand /
arrow / hand at every row (the mail client's list). Fails on a vertical list (a ListView, a Column,
a CardList) with a spacing other than 0 whose delegate has, directly inside it, a MouseArea with
`anchors.fill: parent`. Rows side by side (a Row, a Flow: chips) are separate buttons, not checked.
    python3 tests/rowarea_test.py
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERTICAL = ("ListView", "Column", "CardList")


def blocks(src):
    """Every `Type {` … `}` in the file: (type, start of its body, end), braces matched, strings and
    // comments skipped."""
    out, stack, i, n = [], [], 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            i = src.find("\n", i)
            i = n if i < 0 else i
            continue
        if c in "\"'`":
            j = i + 1
            while j < n and src[j] != c:
                j += 2 if src[j] == "\\" else 1
            i = j + 1
            continue
        if c == "{":
            m = re.search(r"([A-Z]\w*)\s*$", src[max(0, i - 80):i])
            stack.append((m.group(1) if m else "", i + 1))
        elif c == "}" and stack:
            t, start = stack.pop()
            out.append((t, start, i))
        i += 1
    return out


def direct(src, start, end):
    """The text of a block at its own level: what's inside its child blocks left out."""
    out, depth = [], 0
    for c in src[start:end]:
        if c == "{":
            depth += 1
        if depth == 0:
            out.append(c)
        if c == "}":
            depth -= 1
    return "".join(out)


def main():
    bad = []
    for f in sorted(list((ROOT / "pills").rglob("*.qml")) + list((ROOT / "elements").glob("*.qml"))):
        src = f.read_text()
        bs = blocks(src)
        for t, s, e in bs:
            if t not in VERTICAL:
                continue
            own = direct(src, s, e)
            sp = re.search(r"\bspacing:\s*([^\n;]+)", own)
            if not sp or sp.group(1).strip() in ("0", "0.0") or re.search(r"orientation:\s*ListView\.Horizontal", own):
                continue
            # its rows: a ListView's delegate, or a Repeater's straight inside it
            rows = []
            for t2, s2, e2 in bs:
                if not (s <= s2 and e2 <= e) or (t2, s2) == (t, s):
                    continue
                before = src[max(0, s2 - 120):s2]
                if re.search(r"delegate:\s*[A-Z]\w*\s*\{$", before.rstrip()) or re.search(r"delegate:\s*[A-Z]\w*\s*\{\s*$", before):
                    # the delegate of this list (ListView) or of a Repeater right inside it (Column, CardList)
                    holder = max((b for b in bs if b[1] <= s2 - 1 and e2 + 1 <= b[2] and b[1] != s2), key=lambda b: b[1], default=None)
                    if holder and (holder[1], holder[0]) == (s, t) or holder and holder[0] == "Repeater" and \
                            max((b for b in bs if b[1] < holder[1] and holder[2] < b[2]), key=lambda b: b[1], default=(None, None, None))[1] == s:
                        rows.append((s2, e2))
            for s2, e2 in rows:
                for t3, s3, e3 in bs:
                    if t3 != "MouseArea" or not (s2 < s3 and e3 < e2):
                        continue
                    parent = max((b for b in bs if b[1] < s3 and e3 < b[2]), key=lambda b: b[1])
                    if parent[1] == s2 and re.search(r"anchors\.fill:\s*parent\b", direct(src, s3, e3)):
                        bad.append(f"{f.relative_to(ROOT)}:{src[:s3].count(chr(10)) + 1}: a row of a {t} with spacing "
                                   f"{sp.group(1).strip()}: use RowArea (elements/RowArea.qml), not a MouseArea filling it")
    for b in bad:
        print("FAIL", b)
    print(f"{'all rows reach over their gaps' if not bad else f'{len(bad)} rows leave gaps'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
