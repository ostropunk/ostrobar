"""Takes pictures of an area of the screen without pause, and counts those that show magenta, the colour of what a test has
hidden. It ends when the file STOP is there, and prints "SEEN of ALL". Usage: watch_captures.py AREA STOP"""
import os
import subprocess
import sys

area, stop_file = sys.argv[1:]
seen_count = picture_count = 0
while not os.path.exists(stop_file):
    picture = subprocess.run(["grim", "-g", area, "-t", "ppm", "-"], capture_output=True, check=True).stdout
    # The header has three lines, and then come red, green and blue of each pixel.
    pixels = picture.split(b"\n", 3)[3]
    picture_count += 1
    # While the window fades, its colour is mixed with what is behind it.
    seen_count += any(
        red > green + 50 and blue > green + 50 for red, green, blue in zip(pixels[0::3], pixels[1::3], pixels[2::3])
    )
print(f"{seen_count} of {picture_count}")
