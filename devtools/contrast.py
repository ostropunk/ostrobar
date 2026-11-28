#!/usr/bin/env python3
"""How readable each theme is: the contrast of its text colours on the surfaces they're drawn on,
by WCAG 2's formula (https://www.w3.org/TR/WCAG21/#contrast-minimum). AA asks 4.5:1 for normal
text (the bar's is 10–14 px) and 3:1 for large text and for icons and other things you have to see.

    python3 devtools/contrast.py              every theme: what falls short, and each theme's lowest
    python3 devtools/contrast.py nord/dark    one theme, every pair
    python3 devtools/contrast.py --strict     exit 1 when a text pair falls short (tests/contrast_test.py)
    python3 devtools/contrast.py --readable   as config.json's "contrast": "readable" makes them (Theme.qml legible)

The pairs: the text roles (text … textFaint, and the roles shown as text: accent, highlight, success,
warning, error) on bg, bgRaised and bgHigh; accent on border (a selected chip); textOnAccent on the
colours it sits on. A theme's
colours are worked out as Theme.qml does: its "colors" naming palette entries, other roles or
colours, over the theme it inherits.
"""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE / "elements" / "scripts"))
import configtext       # noqa: E402  JSON with // comments

TEXT = ["text", "textSoft", "textDim", "textFaint", "accent", "highlight", "success", "warning", "error"]
SURFACES = ["bg", "bgRaised", "bgHigh"]
ON_ACCENT = ["accent", "highlight", "success", "warning", "error"]
AA_TEXT, AA_LARGE = 4.5, 3.0


def load(name):
    """A theme ("nord/dark" or "base") merged over what it inherits, as Theme.qml merges them."""
    path = HERE / "themes" / f"{name}.json"
    own = configtext.loads(path.read_text())
    parent = load(own["inherits"]) if own.get("inherits") else {}
    out = dict(parent)
    for k, v in own.items():
        out[k] = {**parent[k], **v} if isinstance(v, dict) and isinstance(parent.get(k), dict) else v
    return out


def colour(theme, key, depth=0):
    """A role → "#rrggbb", as Theme.pick: a palette name, another role, or a colour."""
    v = theme.get("colors", {}).get(key)
    if v is None:
        return None
    if v in theme.get("palette", {}):
        return theme["palette"][v]
    if v != key and v in theme.get("colors", {}) and depth < 4:
        return colour(theme, v, depth + 1)
    return v


def luminance(hex_):
    h = hex_.lstrip("#")[:6]
    rgb = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    lin = [c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def ratio(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def hex_of(rgb):
    return "#" + "".join(f"{round(v * 255):02x}" for v in rgb)


def legible(theme, hex_, key=""):
    """Theme.qml's legible(): towards black (a light background) or white until it reads on all
    three surfaces (the accent: on border too, a selected chip's)."""
    surfaces = [colour(theme, s) for s in SURFACES + (["border"] if key == "accent" else [])]
    h = hex_.lstrip("#")[:6]
    c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    to = 0 if luminance(colour(theme, "bg")) > 0.4 else 1
    for i in range(21):
        m = hex_of([v + (to - v) * i / 20 for v in c])
        if all(ratio(m, s) >= AA_TEXT for s in surfaces):
            return m
    return hex_of([to] * 3)


READABLE = False


def shown(theme, key):
    """The colour as the bar shows it (lifted when READABLE, for the text roles)."""
    c = colour(theme, key)
    return legible(theme, c, key) if READABLE and c and key in TEXT else c


def pairs(theme):
    """[(fg role, bg role, ratio)] for the theme."""
    out = []
    for fg in TEXT:
        for bg in SURFACES:
            a, b = shown(theme, fg), colour(theme, bg)
            if a and b:
                out.append((fg, bg, ratio(a, b)))
    a, b = shown(theme, "accent"), colour(theme, "border")     # a selected chip
    if a and b:
        out.append(("accent", "border", ratio(a, b)))
    for bg in ON_ACCENT:
        a, b = colour(theme, "textOnAccent"), shown(theme, bg)
        if a and b:
            out.append(("textOnAccent", bg, ratio(a, b)))
    return out


def themes():
    return sorted(f"{p.parent.name}/{p.stem}" for p in (HERE / "themes").glob("*/*.json"))


def main(argv):
    global READABLE
    READABLE = "--readable" in argv
    strict = "--strict" in argv
    names = [a for a in argv if not a.startswith("--")]
    one = len(names) == 1
    bad_any = False
    for name in names or themes():
        t = load(name)
        ps = pairs(t)
        low = [p for p in ps if p[2] < AA_TEXT]
        bad_any |= bool(low)
        worst = min(ps, key=lambda p: p[2])
        print(f"{name}: lowest {worst[2]:.2f} ({worst[0]} on {worst[1]}); "
              + (f"{len(low)} of {len(ps)} pairs under {AA_TEXT}" if low else f"all {len(ps)} pairs ≥ {AA_TEXT}"))
        for fg, bg, r in (ps if one else low):
            mark = "  " if r >= AA_TEXT else "~ " if r >= AA_LARGE else "✗ "
            print(f"   {mark}{fg:13} on {bg:9} {r:5.2f}  {shown(t, fg)} / {shown(t, bg)}")
    if not one:
        print(f"\n✗ under {AA_LARGE} (hard to read at any size) · ~ under {AA_TEXT} (AA for normal text)")
    return 1 if strict and bad_any else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
