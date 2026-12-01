#!/usr/bin/env python3
"""The ostrobar logo: a capsule pill, "ostro" on its left half (the theme's pill colours) and "bar"
on its right (the accent), in the bar's font, Hurmit Nerd Font Bold (OFL), as outlines.

    python3 devtools/logo.py            docs/images/logo/<theme>-<variant>.svg for every theme,
                                        ostrobar.svg (the default theme's) and all-themes.svg,
                                        and commands/fetch-text.pgm (the text, for commands/fetch.py)
    python3 devtools/logo.py --check    exit 1 when any of them is out of date

Needs fontTools and Pillow (python-fonttools, python-pillow) and the font (otf-hermit-nerd).
"""
import sys
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
import contrast     # noqa: E402  the themes, loaded and resolved as Theme.qml does

HERE = contrast.HERE
FONT = Path("/usr/share/fonts/OTF/HurmitNerdFont-Bold.otf")
OUT = HERE / "docs" / "images" / "logo"
MASK = HERE / "commands" / "fetch-text.pgm"
DEFAULT = "everforest/dark"

# the pill, in px: its height, the font size, each half's width (the same: a capsule's halves)
H, SIZE, STROKE = 112, 64, 3
HALF = 280
LEFT, RIGHT = "ostro", "bar"


def themes():
    return sorted(str(p.relative_to(HERE / "themes").with_suffix("")) for p in (HERE / "themes").glob("*/*.json"))


def glyphs(font, text, x, baseline, scale):
    """The text's outlines as one SVG path, its left edge at x, on the baseline."""
    gs, cmap, hmtx = font.getGlyphSet(), font.getBestCmap(), font["hmtx"]
    pen = SVGPathPen(gs)
    for ch in text:
        name = cmap[ord(ch)]
        gs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, x, baseline)))
        x += hmtx[name][0] * scale
    return pen.getCommands()


def width(font, text, scale):
    cmap, hmtx = font.getBestCmap(), font["hmtx"]
    return sum(hmtx[cmap[ord(c)]][0] for c in text) * scale


def layout(font):
    """Where each word goes: its left edge (centred in its half, nudged off the round end) and the
    baseline (the lowercase letters' middle on the pill's middle)."""
    s = SIZE / font["head"].unitsPerEm
    xh = font["OS/2"].sxHeight * s
    baseline = H / 2 + xh / 2
    nudge = H * 0.08
    lx = HALF / 2 + nudge - width(font, LEFT, s) / 2
    rx = HALF + HALF / 2 - nudge - width(font, RIGHT, s) / 2
    return s, baseline, lx, rx


def svg(font, theme_name, standalone=True, dx=0, dy=0):
    t = contrast.load(theme_name)
    c = lambda k: contrast.colour(t, k)      # noqa: E731
    s, baseline, lx, rx = layout(font)
    r, w, o = H / 2, 2 * HALF, STROKE / 2
    # each half: a straight edge in the middle, a round end outside
    left = f"M{HALF},{o} H{r} A{r - o},{r - o} 0 0 0 {r},{H - o} H{HALF} Z"
    right = f"M{HALF},{o} H{w - r} A{r - o},{r - o} 0 0 1 {w - r},{H - o} H{HALF} Z"
    name = f'{t.get("name", theme_name)} {t.get("variant", "")}'.strip()
    body = (f'<g transform="translate({dx},{dy})">\n'
            f'  <path d="{left}" fill="{c("bg")}"/>\n'
            f'  <path d="{right}" fill="{c("accent")}"/>\n'
            f'  <rect x="{o}" y="{o}" width="{w - STROKE}" height="{H - STROKE}" rx="{r - o}" '
            f'fill="none" stroke="{c("border")}" stroke-width="{STROKE}"/>\n'
            f'  <path d="{glyphs(font, LEFT, lx, baseline, s)}" fill="{c("text")}"/>\n'
            f'  <path d="{glyphs(font, RIGHT, rx, baseline, s)}" fill="{c("textOnAccent")}"/>\n'
            f'</g>\n')
    if not standalone:
        return body
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {H}" width="{w}" height="{H}" '
            f'role="img" aria-label="ostrobar">\n<title>ostrobar ({name})</title>\n{body}</svg>\n')


def sheet(font, names):
    """Every theme's logo, two to a row."""
    gap, cols = 24, 2
    rows = (len(names) + cols - 1) // cols
    w, h = cols * 2 * HALF + (cols + 1) * gap, rows * H + (rows + 1) * gap
    parts = [svg(font, n, False, gap + (i % cols) * (2 * HALF + gap), gap + (i // cols) * (H + gap))
             for i, n in enumerate(names)]
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'role="img" aria-label="ostrobar, in every theme">\n<title>ostrobar, in every theme</title>\n'
            + "".join(parts) + "</svg>\n")


def mask(font):
    """The two words, white on black, where they sit on the pill (2× the logo's size): the text
    commands/fetch.py prints on its pill. As a PGM, so it reads it without Pillow."""
    from PIL import Image, ImageDraw, ImageFont
    k = 2
    s, baseline, lx, rx = layout(font)
    img = Image.new("L", (2 * HALF * k, H * k), 0)
    d = ImageDraw.Draw(img)
    f = ImageFont.truetype(str(FONT), SIZE * k)
    for word, x in ((LEFT, lx), (RIGHT, rx)):
        d.text((x * k, baseline * k), word, font=f, fill=255, anchor="ls")
    return b"P5\n%d %d\n255\n" % img.size + img.tobytes()


def outputs():
    font = TTFont(str(FONT))
    names = themes()
    out = {OUT / f"{n.replace('/', '-')}.svg": svg(font, n).encode() for n in names}
    out[OUT / "ostrobar.svg"] = svg(font, DEFAULT).encode()
    out[OUT / "all-themes.svg"] = sheet(font, names).encode()
    out[MASK] = mask(font)
    return out


def main():
    check = "--check" in sys.argv
    stale = []
    for path, data in outputs().items():
        if path.exists() and path.read_bytes() == data:
            continue
        stale.append(path.relative_to(HERE))
        if not check:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
    for p in stale:
        print(("out of date: " if check else "wrote ") + str(p))
    sys.exit(1 if check and stale else 0)


if __name__ == "__main__":
    main()
