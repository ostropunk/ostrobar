"""Whether the keyboard's ring is as far over a line of text as under it, beside a button as high as the line.
check_focus_ring.py SHOT.png X BUTTON (X: a column through the ring with no text in it; BUTTON: one through the button)"""
import subprocess, sys

picture, ring_x, button_x = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])


def column(column_x, top=30, height=60):
    pixels = subprocess.run(["magick", picture, "-crop", f"1x{height}+{column_x}+{top}", "+repage", "-depth", "8", "rgb:-"], capture_output=True, check=True).stdout
    return [tuple(pixels[i:i + 3]) for i in range(0, len(pixels), 3)]


ring_rows = [y for y, (r, g, b) in enumerate(column(ring_x)) if g > r + 20 and g > 120]
background = column(button_x)[0]
button_rows = [y for y, color in enumerate(column(button_x)) if sum(abs(value - background_value) for value, background_value in zip(color, background)) > 20]
offset = (ring_rows[0] + ring_rows[-1]) / 2 - (button_rows[0] + button_rows[-1]) / 2
print("level" if abs(offset) <= 0.5 else f"{offset:+} px")
