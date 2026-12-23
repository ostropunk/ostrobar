"""Whether the first tab's icon and text are in the middle of their box, to half a pixel. level.py SHOT.png (a bar
along the top, dark theme, scale 1, a text of capitals)"""
import subprocess, sys

W, H = 120, 34
raw = subprocess.run(["magick", sys.argv[1], "-crop", f"{W}x{H}+0+0", "+repage", "-colorspace", "gray", "-depth", "8", "gray:-"],
                     capture_output=True, check=True).stdout
px = lambda x, y: raw[y * W + x]
box = [y for y in range(H) if px(16, y) > 30]
middle = (box[0] + box[-1] + 1) / 2
columns = [x for x in range(W) if any(px(x, y) > 110 for y in range(H))]
# The dots of the icon are 1 pixel apart, and the text is further away.
cut = next(b for a, b in zip(columns, columns[1:]) if b - a > 3)
said = []
for name, part in (("icon", [x for x in columns if x < cut]), ("text", [x for x in columns if x >= cut])):
    ink = [sum(max(0, px(x, y) - 60) for x in part) for y in range(H)]
    rows = [y for y, v in enumerate(ink) if v > max(ink) * 0.12]
    off = (rows[0] + rows[-1] + 1) / 2 - middle
    said.append(f"{name} ok" if abs(off) <= 0.5 else f"{name} {off:+} px")
print(", ".join(said))
