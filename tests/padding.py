#!/usr/bin/env python3
"""padding.py <bar.png> <pills.json>: each pill's empty room left and right of what it shows, measured
from the pixels (a pill's own colour is read just inside its left edge; a pixel counts as drawn when
it differs from that by more than 25 in R+G+B). Flags a pill off by 2 px or more.

    grim -g "0,0 <screen width>x40" bar.png; qs ipc -p … call bar pills > pills.json
    tests/padding.py bar.png pills.json

Take the shot with the pointer away from the bar (`lib.sh rest`): a hovered pill changes colour.
A badge in a pill's corner (⚙'s dot) counts as drawn too."""
import json, subprocess, sys

png, pills = sys.argv[1], json.load(open(sys.argv[2]))
bad = 0
for p in pills:
    x, y, w, h = p["x"], p["y"], p["width"], p["height"]
    if w < 8:
        continue
    raw = subprocess.run(["magick", png, "-crop", f"{w}x{h}+{x}+{y}", "+repage", "-depth", "8", "rgb:-"],
                         capture_output=True).stdout
    px = [[tuple(raw[(r * w + c) * 3:(r * w + c) * 3 + 3]) for c in range(w)] for r in range(h)]
    bg = px[h // 2][1]
    drawn = lambda c: sum(abs(a - b) for a, b in zip(c, bg)) > 25
    cols = [c for c in range(2, w - 2) if any(drawn(px[r][c]) for r in range(3, h - 3))]
    if not cols:
        print(f"{p['type']:14} (nothing drawn)")
        continue
    left, right = cols[0], w - 1 - cols[-1]
    off = abs(left - right) >= 2
    bad += off
    print(f"{p['type']:14} w={w:3}  left {left:2}  right {right:2}" + ("  <-- off by %d" % (left - right) if off else ""))
sys.exit(1 if bad else 0)
