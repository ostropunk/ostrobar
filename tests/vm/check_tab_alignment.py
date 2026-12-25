"""Whether the first tab's icon and text are in the middle of their box, to half a pixel. check_tab_alignment.py SHOT.png (a bar
along the top, dark theme, scale 1, a text of capitals)"""
import subprocess, sys

WIDTH, HEIGHT = 120, 34
pixels = subprocess.run(["magick", sys.argv[1], "-crop", f"{WIDTH}x{HEIGHT}+0+0", "+repage", "-colorspace", "gray", "-depth", "8", "gray:-"],
                     capture_output=True, check=True).stdout
brightness = lambda x, y: pixels[y * WIDTH + x]
box_rows = [y for y in range(HEIGHT) if brightness(16, y) > 30]
box_middle = (box_rows[0] + box_rows[-1] + 1) / 2
drawn_columns = [x for x in range(WIDTH) if any(brightness(x, y) > 110 for y in range(HEIGHT))]
# The dots of the icon are 1 pixel apart, and the text is further away.
text_start = next(next_column for column, next_column in zip(drawn_columns, drawn_columns[1:]) if next_column - column > 3)
offsets = []
for name, part_columns in (("icon", [x for x in drawn_columns if x < text_start]), ("text", [x for x in drawn_columns if x >= text_start])):
    row_ink = [sum(max(0, brightness(x, y) - 60) for x in part_columns) for y in range(HEIGHT)]
    drawn_rows = [y for y, amount in enumerate(row_ink) if amount > max(row_ink) * 0.12]
    offset = (drawn_rows[0] + drawn_rows[-1] + 1) / 2 - box_middle
    offsets.append(f"{name} ok" if abs(offset) <= 0.5 else f"{name} {offset:+} px")
print(", ".join(offsets))
