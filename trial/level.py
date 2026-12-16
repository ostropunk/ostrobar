"""How far the tabs' text and icons are from the middle of the box, in px (+ is low). level.py SHOT.png (trial closed)"""
import subprocess, sys
for f in sys.argv[1:]:
    raw = subprocess.run(["magick", f, "-crop", "1280x40+0+0", "+repage", "-depth", "8", "gray:-"], capture_output=True).stdout
    px = lambda x, y: raw[y * 1280 + x]
    cols = [x for x in range(1020, 1270) if any(px(x, y) > 110 for y in range(4, 28))]
    parts, run = [], [cols[0]]
    for x in cols[1:]:
        if x - run[-1] > 5: parts.append(run); run = []
        run.append(x)
    parts.append(run)
    out = []
    for p in parts[:4]:      # bell, "3 min", weather, "14°": nothing that goes under the line
        w = [sum(max(0, px(x, y) - 60) for x in range(p[0], p[-1] + 1)) for y in range(4, 28)]
        edge = max(w) * 0.12
        ys = [y for y, v in enumerate(w) if v > edge]
        out.append((ys[0] + ys[-1] + 1) / 2 - 12)
    print(f, "bell, text, weather, text:", out)
