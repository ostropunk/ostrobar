#!/usr/bin/env python3
"""The ostrobar logo: a capsule pill, the word "ostrobar" on it, "ostro" in the theme's pill colours
and "bar" in the accent, looking round (shading, a highlight), in the bar's font, Hurmit Nerd Font Bold (OFL), as outlines.

    python3 devtools/logo.py            docs/images/logo/<theme>-<variant>.svg for every theme,
                                        ostrobar.svg (the default theme's) and all-themes.svg,
                                        and elements/scripts/pillart-text.pgm (the word, for the
                                        terminal's pill: elements/scripts/pillart.py)
    python3 devtools/logo.py --check    exit 1 when any of them is out of date

Needs fontTools and Pillow (python-fonttools, python-pillow) and the font (otf-hermit-nerd).
"""
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
import contrast     # noqa: E402  the themes, loaded and resolved as Theme.qml does

HERE = contrast.HERE
FONT = Path("/usr/share/fonts/OTF/HurmitNerdFont-Bold.otf")
OUT = HERE / "docs" / "images" / "logo"
MASK = HERE / "elements" / "scripts" / "pillart-text.pgm"
DEFAULT = "everforest/dark"

# the pill, in px: its height, the font size, the outline; the space either side of the word
H, SIZE, STROKE = 112, 64, 3
PAD = 70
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
    """One word, "ostrobar", in the middle of the pill; the colours part between its "o" and "b".
    → the scale, the baseline (the lowercase letters' middle on the pill's middle), the word's left
    edge, where the colours part, the pill's width."""
    s = SIZE / font["head"].unitsPerEm
    baseline = H / 2 + font["OS/2"].sxHeight * s / 2
    w = round(width(font, LEFT + RIGHT, s) + 2 * PAD)
    x = PAD
    # the split: halfway between the last letter's ink and the next one's, not through either
    gs, cmap = font.getGlyphSet(), font.getBestCmap()
    edge = x + width(font, LEFT, s)
    ink = lambda ch: _bounds(gs, cmap[ord(ch)])     # noqa: E731  (xMin, yMin, xMax, yMax)
    o_right = edge - width(font, LEFT[-1], s) + ink(LEFT[-1])[2] * s
    b_left = edge + ink(RIGHT[0])[0] * s
    return s, baseline, x, (o_right + b_left) / 2, w


def _bounds(gs, name):
    pen = BoundsPen(gs)
    gs[name].draw(pen)
    return pen.bounds


def svg(font, theme_name, standalone=True, dx=0, dy=0, uid="p"):
    """The pill, made to look round: a shadow below and light above across it (one gradient over
    pill and word alike), and a highlight along its top."""
    t = contrast.load(theme_name)
    c = lambda k: contrast.colour(t, k)      # noqa: E731
    s, baseline, x, split, w = layout(font)
    r, o = H / 2, STROKE / 2
    split = round(split, 2)
    left = f"M{split},0 H{r} A{r},{r} 0 0 0 {r},{H} H{split} Z"
    right = f"M{split},0 H{w - r} A{r},{r} 0 0 1 {w - r},{H} H{split} Z"
    shape = f'<rect width="{w}" height="{H}" rx="{r}"/>'
    dark = 0.38 if not t.get("light") else 0.22
    name = f'{t.get("name", theme_name)} {t.get("variant", "")}'.strip()
    body = (f'<g transform="translate({dx},{dy})">\n'
            f'  <defs>\n'
            f'    <clipPath id="{uid}-clip">{shape}</clipPath>\n'
            f'    <linearGradient id="{uid}-round" x1="0" y1="0" x2="0" y2="1">\n'
            f'      <stop offset="0" stop-color="#fff" stop-opacity="0.30"/>\n'
            f'      <stop offset="0.28" stop-color="#fff" stop-opacity="0.06"/>\n'
            f'      <stop offset="0.55" stop-color="#000" stop-opacity="0"/>\n'
            f'      <stop offset="0.85" stop-color="#000" stop-opacity="{dark * 0.6:.2f}"/>\n'
            f'      <stop offset="1" stop-color="#000" stop-opacity="{dark}"/>\n'
            f'    </linearGradient>\n'
            f'    <linearGradient id="{uid}-ends" x1="0" y1="0" x2="1" y2="0">\n'
            f'      <stop offset="0" stop-color="#000" stop-opacity="{dark * 0.5:.2f}"/>\n'
            f'      <stop offset="{r * 0.9 / w:.3f}" stop-color="#000" stop-opacity="0"/>\n'
            f'      <stop offset="{1 - r * 0.9 / w:.3f}" stop-color="#000" stop-opacity="0"/>\n'
            f'      <stop offset="1" stop-color="#000" stop-opacity="{dark * 0.5:.2f}"/>\n'
            f'    </linearGradient>\n'
            f'    <linearGradient id="{uid}-shine" x1="0" y1="0" x2="0" y2="1">\n'
            f'      <stop offset="0" stop-color="#fff" stop-opacity="0.45"/>\n'
            f'      <stop offset="1" stop-color="#fff" stop-opacity="0"/>\n'
            f'    </linearGradient>\n'
            f'  </defs>\n'
            f'  <g clip-path="url(#{uid}-clip)">\n'
            f'    <path d="{left}" fill="{c("bg")}"/>\n'
            f'    <path d="{right}" fill="{c("accent")}"/>\n'
            f'    <path d="{glyphs(font, LEFT, x, baseline, s)}" fill="{c("text")}"/>\n'
            f'    <path d="{glyphs(font, RIGHT, x + width(font, LEFT, s), baseline, s)}" fill="{c("textOnAccent")}"/>\n'
            f'    <rect width="{w}" height="{H}" fill="url(#{uid}-round)"/>\n'
            f'    <rect width="{w}" height="{H}" fill="url(#{uid}-ends)"/>\n'
            f'    <rect x="{r * 0.55:.1f}" y="{H * 0.09:.1f}" width="{w - r * 1.1:.1f}" height="{H * 0.2:.1f}" '
            f'rx="{H * 0.055:.1f}" fill="url(#{uid}-shine)"/>\n'
            f'  </g>\n'
            f'  <rect x="{o}" y="{o}" width="{w - STROKE}" height="{H - STROKE}" rx="{r - o}" '
            f'fill="none" stroke="{c("border")}" stroke-width="{STROKE}"/>\n'
            f'</g>\n')
    if not standalone:
        return body
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {H}" width="{w}" height="{H}" '
            f'role="img" aria-label="ostrobar">\n<title>ostrobar ({name})</title>\n{body}</svg>\n')


def sheet(font, names):
    """Every theme's logo, two to a row."""
    gap, cols = 24, 2
    pw = layout(font)[4]
    rows = (len(names) + cols - 1) // cols
    w, h = cols * pw + (cols + 1) * gap, rows * H + (rows + 1) * gap
    parts = [svg(font, n, False, gap + (i % cols) * (pw + gap), gap + (i // cols) * (H + gap), f"p{i}")
             for i, n in enumerate(names)]
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'role="img" aria-label="ostrobar, in every theme">\n<title>ostrobar, in every theme</title>\n'
            + "".join(parts) + "</svg>\n")


def mask(font):
    """The word, white on black, where it sits on the pill (2× the logo's size): the text
    elements/scripts/pillart.py prints on its pill. As a PGM, so it reads it without Pillow; its comment says
    where the colours part (0…1 along the pill)."""
    from PIL import Image, ImageDraw, ImageFont
    k = 2
    s, baseline, x, split, w = layout(font)
    img = Image.new("L", (w * k, H * k), 0)
    d = ImageDraw.Draw(img)
    d.text((x * k, baseline * k), LEFT + RIGHT, font=ImageFont.truetype(str(FONT), SIZE * k), fill=255, anchor="ls")
    return b"P5\n# split %.4f\n%d %d\n255\n" % ((split / w,) + img.size) + img.tobytes()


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
