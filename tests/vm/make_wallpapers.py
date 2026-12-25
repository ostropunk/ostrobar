"""make_wallpapers.py FOLDER: a plain picture each, usual.png, nord.png and snow.png, to tell wallpapers apart by a dot."""
import struct
import sys
import zlib


def png_chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


for name, rgb in {"usual": (40, 90, 160), "nord": (200, 170, 40), "snow": (240, 240, 240)}.items():
    rows = (b"\0" + bytes(rgb) * 64) * 64
    with open(f"{sys.argv[1]}/{name}.png", "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 64, 64, 8, 2, 0, 0, 0))
                   + png_chunk(b"IDAT", zlib.compress(rows)) + png_chunk(b"IEND", b""))
