"""The ostrobar pill in 3D, for a terminal: ray-traced once (a capsule, tilted and turned), then
each frame only a lookup as it rolls about its long axis, in 24-bit colour half blocks or in
characters with the words as letters. Used by commands/fetch.py (ostrobar fetch, rolling) and
theming/apply.py (fastfetch's logo in the theme). Only python3: the word comes from pillart-text.pgm,
made by devtools/logo.py with the logo.
"""
import math
from pathlib import Path

LENGTH = 4.0            # the pill's half-length in radii (its width over its height): read_mask() sets it
SPLIT = 0.5             # where its colours part, 0…1 along it: read_mask() sets it
RAMP = " .:-=+*#%"      # --style ascii: the pill, dark to bright
REST = 0.12             # where it stops: the words a little above the middle, as they look centred


def read_mask():
    """The text, as rows of 0…1 (pillart-text.pgm: P5, 8 bit, its comment "# split 0.53");
    the pill's proportions and where its colours part, from it."""
    global LENGTH, SPLIT
    data = (Path(__file__).resolve().parent / "pillart-text.pgm").read_bytes()
    head, px = data.split(b"\n255\n", 1)
    words = head.split()
    SPLIT = float(words[words.index(b"split") + 1])
    w, h = int(words[-2]), int(words[-1])
    LENGTH = w / h
    return w, h, [[px[y * w + x] / 255 for x in range(w)] for y in range(h)]


def rot(yaw, tilt):
    """The pose before the roll: tilted in the screen's plane, then turned about the vertical."""
    cy, sy, ct, st = math.cos(yaw), math.sin(yaw), math.cos(tilt), math.sin(tilt)
    rz = [[ct, -st, 0], [st, ct, 0], [0, 0, 1]]
    ry = [[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]
    return [[sum(ry[i][k] * rz[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def mul(m, v):
    return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]


def mul_t(m, v):
    return [sum(m[k][i] * v[k] for k in range(3)) for i in range(3)]


def hit(o, d):
    """Where a ray meets the capsule (axis x, radius 1, cylinder |x| ≤ LENGTH − 1): the point, or None."""
    L = LENGTH - 1
    best = None
    a = d[1] ** 2 + d[2] ** 2
    if a > 1e-9:
        b = 2 * (o[1] * d[1] + o[2] * d[2])
        c = o[1] ** 2 + o[2] ** 2 - 1
        disc = b * b - 4 * a * c
        if disc >= 0:
            t = (-b - math.sqrt(disc)) / (2 * a)
            if abs(o[0] + t * d[0]) <= L:
                best = t
    for cx in (-L, L):
        oc = [o[0] - cx, o[1], o[2]]
        b = sum(oc[i] * d[i] for i in range(3))
        c = sum(v * v for v in oc) - 1
        disc = b * b - c
        if disc >= 0:
            t = -b - math.sqrt(disc)
            p = o[0] + t * d[0]
            if (cx < 0 and p <= -L or cx > 0 and p >= L) and (best is None or t < best):
                best = t
    return None if best is None else [o[i] + best * d[i] for i in range(3)]


class Pill:
    """The pill on a grid of pixels, worked out once: which samples hit it, and for each its place
    along the pill, its angle round it and its light. The roll only turns the print, never the
    shape, so a frame is only a lookup. Blocks: two square pixels to a terminal cell, one above the
    other. ASCII: a pixel is a cell (twice as tall as wide), and the words are letters on it."""

    SS = 3      # samples per pixel, each way

    def __init__(self, get, width=60, tilt=8, yaw=22, ascii=False):
        """get: a colour role (bg, bgHigh, text, accent, textOnAccent) → (r, g, b)."""
        self.mw, self.mh, self.mask = read_mask()
        self.ascii = ascii
        self.colours = {"left": get("bgHigh"), "right": get("accent"),
                        "leftText": get("text"), "rightText": get("textOnAccent"), "bg": get("bg")}
        m = rot(math.radians(yaw), math.radians(tilt))
        ex = abs(m[0][0]) * (LENGTH - 1) + 1
        ey = abs(m[1][0]) * (LENGTH - 1) + 1
        scale = (width - 1) / (2 * ex)                          # pixels (widths) per radius
        ph = 2 if ascii else 1                                  # a pixel's height, in widths
        self.w = width
        rows = math.ceil((2 * ey * scale / ph + 1) / 2)
        self.h = rows if ascii else 2 * rows
        self.band = ph / 2 / scale                              # ASCII: half a row, in radii
        light = norm([-0.45, 0.65, 0.6])
        half = norm([light[0], light[1], light[2] + 1])
        L = LENGTH - 1
        d = mul_t(m, [0, 0, -1])

        def sample(x, y):
            p = hit(mul_t(m, [x, y, 50]), d)
            if p is None:
                return None
            c = [max(-L, min(L, p[0])), 0, 0]
            n = mul(m, norm([p[i] - c[i] for i in range(3)]))
            diffuse = max(0, sum(n[i] * light[i] for i in range(3)))
            spec = max(0, sum(n[i] * half[i] for i in range(3))) ** 36
            u = (p[0] / LENGTH + 1) / 2
            return (u < SPLIT, int(u * (self.mw - 1)), math.atan2(p[1], p[2]), 0.5 + 0.6 * diffuse, 70 * spec, u)

        to_x = lambda px: (px - self.w / 2) / scale                   # noqa: E731
        to_y = lambda py: (self.h / 2 - py) * ph / scale               # noqa: E731
        self.pixels = [[[s for s in (sample(to_x(px + (sx + 0.5) / self.SS), to_y(py + (sy + 0.5) / self.SS))
                                     for sy in range(self.SS) for sx in range(self.SS)) if s]
                        for px in range(self.w)] for py in range(self.h)]
        # ASCII: the words' letters, each in the column nearest its place along the pill
        self.letters = [[None] * self.w for _ in range(self.h)]
        if ascii:
            centres = [[sample(to_x(px + 0.5), to_y(py + 0.5)) for px in range(self.w)] for py in range(self.h)]
            for word, lo, hi in self.spans():
                for k, ch in enumerate(word):
                    uc = lo + (hi - lo) * (k + 0.5) / len(word)
                    for py, row in enumerate(centres):
                        on = [(abs(c[5] - uc), px) for px, c in enumerate(row) if c]
                        if on:
                            du, px = min(on)
                            if du < 0.75 / (scale * 2 * LENGTH):
                                self.letters[py][px] = (ch, row[px][2])

    def spans(self):
        """Where each word lies along the pill (0…1), from the mask."""
        cols = [any(self.mask[y][x] > 0.5 for y in range(self.mh)) for x in range(self.mw)]
        mid = round(SPLIT * (self.mw - 1))
        out = []
        for word, rng in (("ostro", range(0, mid)), ("bar", range(mid, self.mw))):
            xs = [x for x in rng if cols[x]]
            out.append((word, xs[0] / (self.mw - 1), xs[-1] / (self.mw - 1)))
        return out

    def frame(self, angle):
        """Each pixel: its colour, how much of it the pill covers, its light and (ASCII) its letter,
        rolled by angle (radians)."""
        out = []
        mh, mask, col, ascii = self.mh, self.mask, self.colours, self.ascii
        for row, letters in zip(self.pixels, self.letters):
            orow = []
            for samples, letter in zip(row, letters):
                if not samples:
                    orow.append(None)
                    continue
                r = g = b = 0.0
                shade_sum = 0.0
                for left, u, a0, shade, spec, _ in samples:
                    base = col["left"] if left else col["right"]
                    t = 0
                    if not ascii:
                        a = (a0 - angle + math.pi / 2) % math.pi - math.pi / 2
                        t = mask[int((1 - math.sin(a)) / 2 * (mh - 1))][u]
                    ink = col["leftText"] if left else col["rightText"]
                    r += (base[0] + (ink[0] - base[0]) * t) * shade + spec
                    g += (base[1] + (ink[1] - base[1]) * t) * shade + spec
                    b += (base[2] + (ink[2] - base[2]) * t) * shade + spec
                    shade_sum += shade
                n = len(samples)
                cover = n / self.SS ** 2
                bg = col["bg"]
                rgb = tuple(min(255, round(c / n * cover + bg[i] * (1 - cover))) for i, c in enumerate((r, g, b)))
                shown = None
                if letter:
                    a = (letter[1] - angle + math.pi / 2) % math.pi - math.pi / 2
                    if abs(math.sin(a)) < self.band:
                        left = samples[0][0]
                        shown = (letter[0], col["leftText"] if left else col["rightText"])
                orow.append((rgb, cover, shade_sum / n, shown))
            out.append(orow)
        return out


def norm(v):
    s = math.sqrt(sum(c * c for c in v))
    return [c / s for c in v]


# --- to the terminal ------------------------------------------------------------------------------

def lines(pixels, style):
    """The frame as text: a line per terminal row, each exactly as wide as the pill."""
    on = lambda p: p is not None and p[1] >= 0.25     # noqa: E731
    out = []
    if style == "ascii":
        for row in pixels:
            s, last = [], None
            for p in row:
                if not on(p):
                    code, ch = "\x1b[0m", " "
                elif p[3]:
                    code, ch = "\x1b[0;1;38;2;%d;%d;%dm" % p[3][1], p[3][0]
                else:
                    k = (p[2] - 0.5) / 0.6
                    code, ch = "\x1b[0;38;2;%d;%d;%dm" % p[0], RAMP[max(1, min(len(RAMP) - 1, 1 + int(k * (len(RAMP) - 1))))]
                if code != last:
                    s.append(code)
                    last = code
                s.append(ch)
            out.append("".join(s) + "\x1b[0m")
        return out
    for y in range(0, len(pixels), 2):
        top, bottom = pixels[y], pixels[y + 1]
        s, last = [], None
        for t, b in zip(top, bottom):
            if on(t) and on(b):
                code, ch = "\x1b[38;2;%d;%d;%d;48;2;%d;%d;%dm" % (t[0] + b[0]), "▀"
            elif on(t):
                code, ch = "\x1b[49;38;2;%d;%d;%dm" % t[0], "▀"
            elif on(b):
                code, ch = "\x1b[49;38;2;%d;%d;%dm" % b[0], "▄"
            else:
                code, ch = "\x1b[0m", " "
            if code != last:
                s.append(code)
                last = code
            s.append(ch)
        out.append("".join(s) + "\x1b[0m")
    return out


def still(get, width=60):
    """The still pill as lines, and its width, for a logo file (theming/apply.py's fastfetch)."""
    pill = Pill(get, width)
    return lines(pill.frame(REST), "blocks"), pill.w
