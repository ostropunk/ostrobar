#!/usr/bin/env python3
"""The map in the theme's colours (pills/atlas/scripts/mapstyle.py), without the internet: a small style
in OpenFreeMap's shape, recoloured for a dark and a light theme:

1. every colour in it comes from the theme's palette (mapstyle.palette): none of the style's own is left;
2. nothing drawn as a picture is left (the relief, fill patterns): they can't follow a theme;
3. the water leans to the theme's blue and the woods to its green, in a dark and a light theme alike, and
   the background is the theme's;
4. labels are the theme's text colours with a halo of its background;
5. the style fetched is left as it was (recolour copies it).
    python3 tests/mapstyle_test.py
"""
import copy
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "pills", "atlas", "scripts"))
import mapstyle  # noqa: E402

STYLE = {
    "version": 8,
    "sources": {"openmaptiles": {"type": "vector"}, "ne2_shaded": {"type": "raster"}},
    "layers": [
        {"id": "background", "type": "background", "paint": {"background-color": "#f8f4f0"}},
        {"id": "natural_earth", "type": "raster", "source": "ne2_shaded"},
        {"id": "park", "type": "fill", "source-layer": "park", "paint": {"fill-color": "#d8e8c8", "fill-opacity": 0.7}},
        {"id": "landcover_wood", "type": "fill", "source-layer": "landcover", "paint": {"fill-color": "hsla(98,61%,72%,0.7)"}},
        {"id": "landcover_wetland", "type": "fill", "source-layer": "landcover", "paint": {"fill-pattern": "wetland_bg_11"}},
        {"id": "water", "type": "fill", "source-layer": "water", "paint": {"fill-color": "rgb(158,189,255)"}},
        {"id": "waterway_river", "type": "line", "source-layer": "waterway", "paint": {"line-color": "#a0c8f0"}},
        {"id": "building", "type": "fill", "source-layer": "building",
         "paint": {"fill-color": {"base": 1, "stops": [[15.5, "#f2eae2"], [16, "#dfdbd7"]]}, "fill-outline-color": "#cfc8c0"}},
        {"id": "road_motorway_casing", "type": "line", "source-layer": "transportation", "paint": {"line-color": "#e9ac77"}},
        {"id": "road_motorway", "type": "line", "source-layer": "transportation", "paint": {"line-color": "#fc8"}},
        {"id": "road_minor", "type": "line", "source-layer": "transportation", "paint": {"line-color": "#fff"}},
        {"id": "place_city", "type": "symbol", "source-layer": "place", "layout": {"text-field": "{name}"},
         "paint": {"text-color": "#333", "text-halo-color": "#fff"}},
        {"id": "water_name", "type": "symbol", "source-layer": "water_name", "layout": {"text-field": "{name}"},
         "paint": {"text-color": "#5d60be"}},
    ],
}
THEMES = {
    "dark": {"bg": "#2d353b", "text": "#d3c6aa", "textDim": "#9da9a0", "textSoft": "#b8b09a",
             "blue": "#7fbbb3", "green": "#a7c080", "yellow": "#dbbc7f", "orange": "#e69875"},
    "light": {"bg": "#fbf1c7", "text": "#3c3836", "textDim": "#665c54", "textSoft": "#504945",
              "blue": "#076678", "green": "#79740e", "yellow": "#b57614", "orange": "#af3a03"},
}
fails = []


def check(name, ok, got=""):
    if not ok:
        fails.append(f"{name}{': ' + str(got) if got != '' else ''}")


def colours_in(value):
    if isinstance(value, str):
        return [value] if value.startswith(("#", "rgb", "hsl")) else []
    if isinstance(value, list):
        return [c for v in value for c in colours_in(v)]
    if isinstance(value, dict):
        return [c for v in value.values() for c in colours_in(v)]
    return []


def lean(c, towards, bg):
    """How far c is from bg towards `towards` (0: bg, 1: towards), roughly: by the channel that moves most."""
    a, b, x = mapstyle._rgb(bg), mapstyle._rgb(towards), mapstyle._rgb(c)
    i = max(range(3), key=lambda k: abs(b[k] - a[k]))
    return (x[i] - a[i]) / (b[i] - a[i]) if b[i] != a[i] else 0


before = copy.deepcopy(STYLE)
for name, theme in THEMES.items():
    s = mapstyle.recolour(STYLE, theme)
    pal = set(mapstyle.palette(theme).values())
    by = {l["id"]: l for l in s["layers"]}
    for layer in s["layers"]:
        for c in colours_in(layer.get("paint", {})):
            check(f"{name}: {layer['id']} keeps a colour of its own", c in pal or c in {mapstyle.mix(p, theme['text'], 0.08) for p in pal}, c)
        check(f"{name}: {layer['id']} is drawn as a picture", "fill-pattern" not in layer.get("paint", {}))
    check(f"{name}: the relief is left out", "natural_earth" not in by and "ne2_shaded" not in s["sources"])
    check(f"{name}: the background is the theme's", by["background"]["paint"]["background-color"] == theme["bg"])
    w = lean(by["water"]["paint"]["fill-color"], theme["blue"], theme["bg"])
    check(f"{name}: the water leans to the theme's blue", 0.2 < w < 0.8, round(w, 2))
    g = lean(by["landcover_wood"]["paint"]["fill-color"], theme["green"], theme["bg"])
    check(f"{name}: the woods lean to the theme's green", 0.1 < g < 0.6, round(g, 2))
    check(f"{name}: a place's name in the theme's text colour", by["place_city"]["paint"]["text-color"] == theme["text"])
    check(f"{name}: labels with a halo of the background", by["place_city"]["paint"]["text-halo-color"] == theme["bg"]
          and by["water_name"]["paint"]["text-halo-color"] == theme["bg"])
    check(f"{name}: a motorway apart from a street", by["road_motorway"]["paint"]["line-color"] != by["road_minor"]["paint"]["line-color"])
check("the style fetched is left as it was", STYLE == before)

# 6. a scheme with no variant of the other kind (the map set light or dark above it): its colours made
# over ("flip"), each hue kept, the background that kind, the text readable on it, the hues apart from it
def light_of(c):
    return mapstyle._lightness(c)[1]


def contrast(a, b):
    def lum(c):
        ch = [v / 255 for v in mapstyle._rgb(c)]
        ch = [v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4 for v in ch]
        return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2]
    x, y = sorted((lum(a), lum(b)), reverse=True)
    return (x + 0.05) / (y + 0.05)


for name, theme in THEMES.items():
    for want in ("light", "dark"):
        f = mapstyle.flipped(theme, want)
        tag = f"{name} made {want}"
        check(f"{tag}: the background is {want}", (light_of(f["bg"]) > 0.85) if want == "light" else (light_of(f["bg"]) < 0.2), f["bg"])
        check(f"{tag}: the text readable on it", contrast(f["text"], f["bg"]) >= 7, round(contrast(f["text"], f["bg"]), 1))
        check(f"{tag}: the dim text readable on it", contrast(f["textDim"], f["bg"]) >= 3, round(contrast(f["textDim"], f["bg"]), 1))
        for hue in ("blue", "green", "yellow", "orange"):
            check(f"{tag}: {hue} stands out from the background", contrast(f[hue], f["bg"]) >= 2, round(contrast(f[hue], f["bg"]), 1))
            h0, h1 = mapstyle._lightness(theme[hue])[0], mapstyle._lightness(f[hue])[0]
            check(f"{tag}: {hue} keeps its hue", min(abs(h0 - h1), 1 - abs(h0 - h1)) < 0.03, (h0, h1))
    s = mapstyle.recolour(STYLE, dict(theme, flip="light" if name == "dark" else "dark"))
    by = {l["id"]: l for l in s["layers"]}
    check(f"{name}: \"flip\" draws the map in the made-over colours",
          by["background"]["paint"]["background-color"] == mapstyle.flipped(theme, "light" if name == "dark" else "dark")["bg"])

for f in fails:
    print("FAIL", f)
print("mapstyle: " + ("ok" if not fails else f"{len(fails)} problem(s)"))
sys.exit(1 if fails else 0)
