#!/usr/bin/env python3
"""fastfetch with the ostrobar logo: the pill (docs/images/logo/), tilted, rolling about its long axis
in your theme's colours, until it settles with the name to the front.

    ostrobar fetch                       fastfetch, its logo the rolling pill
    ostrobar fetch --print               just the pill, still (for fastfetch's "logo": see below)
    ostrobar fetch --spin                just the pill, rolling
    ostrobar fetch -- --structure Title:OS:Kernel    anything after -- goes to fastfetch

    --theme everforest/light    a theme other than the bar's     --width 60    the pill's width (columns)
    --style blocks|ascii        half blocks (sharp) or characters --turns 1    how far it rolls
    --seconds 2.4               how long it rolls                --tilt 8 --yaw 22    the pose (degrees)

The pill is drawn in 24-bit colour (your terminal needs it: kitty, foot, alacritty, wezterm … do).
For a still logo in plain fastfetch:  ostrobar fetch --print > ~/.config/fastfetch/ostrobar.txt
and in fastfetch's config.jsonc:  "logo": {"type": "file-raw", "source": "~/.config/fastfetch/ostrobar.txt"}
(--print says the width and height fastfetch needs, on stderr).

Only python3; the text comes from commands/fetch-text.pgm, made by devtools/logo.py.
"""
import argparse
import math
import os
import shutil
import signal
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE / "elements" / "scripts"))
import configtext       # noqa: E402  JSON with // comments

CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "config.json"
LENGTH = 4.0            # the pill's half-length in radii (its width over its height): read_mask() sets it
SPLIT = 0.5             # where its colours part, 0…1 along it: read_mask() sets it
RAMP = " .:-=+*#%"      # --style ascii: the pill, dark to bright
REST = 0.12             # where it stops: the words a little above the middle, as they look centred


# --- the theme ------------------------------------------------------------------------------------

def theme_name():
    for path in (CONFIG, HERE / "config.default.json"):
        try:
            name = configtext.loads(path.read_text()).get("theme")
        except (OSError, ValueError):
            continue
        if name:
            return name
    return "everforest/dark"


def load(name):
    path = HERE / "themes" / f"{name}.json"
    own = configtext.loads(path.read_text())
    parent = load(own["inherits"]) if own.get("inherits") else {}
    out = dict(parent)
    for k, v in own.items():
        out[k] = {**parent[k], **v} if isinstance(v, dict) and isinstance(parent.get(k), dict) else v
    return out


def colour(theme, key, depth=0):
    v = theme.get("colors", {}).get(key)
    if v is None:
        return (128, 128, 128)
    if v in theme.get("palette", {}):
        v = theme["palette"][v]
    elif v != key and v in theme.get("colors", {}) and depth < 4:
        return colour(theme, v, depth + 1)
    h = v.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


# --- the pill -------------------------------------------------------------------------------------

def read_mask():
    """The text, as rows of 0…1 (commands/fetch-text.pgm: P5, 8 bit, its comment "# split 0.53");
    the pill's proportions and where its colours part, from it."""
    global LENGTH, SPLIT
    data = (HERE / "commands" / "fetch-text.pgm").read_bytes()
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

    def __init__(self, theme, width, tilt, yaw, ascii=False):
        self.mw, self.mh, self.mask = read_mask()
        self.ascii = ascii
        self.colours = {"left": colour(theme, "bgHigh"), "right": colour(theme, "accent"),
                        "leftText": colour(theme, "text"), "rightText": colour(theme, "textOnAccent"),
                        "bg": colour(theme, "bg")}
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


def ease(t):
    """Quick at first, slow to a stop."""
    return 1 - (1 - t) ** 3


def animate(pill, args, up, column):
    """Roll the pill where it's already drawn: `up` rows above the cursor, from `column`."""
    frames = max(2, int(args.seconds * 30))
    total = args.turns * 2 * math.pi
    out = sys.stdout
    out.write("\x1b[?25l")
    try:
        for i in range(frames + 1):
            start = time.monotonic()
            rows = lines(pill.frame(total * (ease(i / frames) - 1) + REST), args.style)
            buf = ["\x1b7", f"\x1b[{up}A" if up else ""]
            for row in rows:
                buf.append("\r" + (f"\x1b[{column}C" if column else "") + row + "\x1b[1B")
            buf.append("\x1b8")
            out.write("".join(buf))
            out.flush()
            time.sleep(max(0, 1 / 30 - (time.monotonic() - start)))
    finally:
        out.write("\x1b[?25h")
        out.flush()


def fetch(pill, args, extra):
    """Roll the pill, then fastfetch over it: the still pill where it stopped, the facts beside it.
    fastfetch takes this process's place (exec), so it sees your shell as its parent, not python."""
    still = lines(pill.frame(REST), args.style)
    if not shutil.which("fastfetch"):
        print("ostrobar fetch: fastfetch isn't installed (sudo pacman -S fastfetch); the pill alone:", file=sys.stderr)
        print("\n".join(still))
        return
    logo = Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / f"ostrobar-fetch-{os.getuid()}.txt"
    logo.write_text("\n".join(still) + "\n")
    pad_top, pad_left = 1, 2
    if sys.stdout.isatty() and args.seconds > 0 and len(still) + pad_top < shutil.get_terminal_size().lines:
        sys.stdout.write("\n" * pad_top + "".join(" " * pad_left + row + "\n" for row in still))
        animate(pill, args, len(still), pad_left)
        sys.stdout.write(f"\x1b[{len(still) + pad_top}A\r")
        sys.stdout.flush()
    os.execvp("fastfetch", ["fastfetch", "--logo-type", "file-raw", "--logo", str(logo),
                            "--logo-width", str(pill.w), "--logo-height", str(len(still)),
                            "--logo-padding-top", str(pad_top), "--logo-padding-left", str(pad_left), *extra])


def main():
    argv = sys.argv[1:]
    extra = argv[argv.index("--") + 1:] if "--" in argv else []
    argv = argv[:argv.index("--")] if "--" in argv else argv
    ap = argparse.ArgumentParser(prog="ostrobar fetch", description=__doc__.split("\n\n")[0])
    ap.add_argument("--theme", default=None)
    ap.add_argument("--width", type=int, default=60)
    ap.add_argument("--style", choices=["blocks", "ascii"], default="blocks")
    ap.add_argument("--turns", type=float, default=1.0)
    ap.add_argument("--seconds", type=float, default=2.4)
    ap.add_argument("--tilt", type=float, default=8)
    ap.add_argument("--yaw", type=float, default=22)
    ap.add_argument("--print", action="store_true", dest="still")
    ap.add_argument("--spin", action="store_true")
    args = ap.parse_args(argv)
    try:
        theme = load(args.theme or theme_name())
    except (OSError, ValueError) as e:
        sys.exit(f"ostrobar fetch: no theme {args.theme or theme_name()!r} ({e})")
    pill = Pill(theme, max(16, args.width), args.tilt, args.yaw, args.style == "ascii")
    signal.signal(signal.SIGINT, lambda *_: (sys.stdout.write("\x1b[?25h\n"), sys.exit(130)))
    if args.still:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        print(f'"width": {pill.w}, "height": {len(rows)}', file=sys.stderr)
    elif args.spin:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        animate(pill, args, len(rows), 0)
    else:
        fetch(pill, args, extra)


if __name__ == "__main__":
    main()
