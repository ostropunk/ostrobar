"""Whether the keyboard's ring is as far over a line of text as under it, beside a button as high as the line.
ring.py SHOT.png X BUTTON (X: a column through the ring with no text in it; BUTTON: one through the button)"""
import subprocess, sys

shot, x, button = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])


def column(at, top=30, height=60):
    raw = subprocess.run(["magick", shot, "-crop", f"1x{height}+{at}+{top}", "+repage", "-depth", "8", "rgb:-"], capture_output=True, check=True).stdout
    return [tuple(raw[i:i + 3]) for i in range(0, len(raw), 3)]


ring = [y for y, (r, g, b) in enumerate(column(x)) if g > r + 20 and g > 120]
behind = column(button)[0]
box = [y for y, color in enumerate(column(button)) if sum(abs(a - b) for a, b in zip(color, behind)) > 20]
off = (ring[0] + ring[-1]) / 2 - (box[0] + box[-1]) / 2
print("level" if abs(off) <= 0.5 else f"{off:+} px")
