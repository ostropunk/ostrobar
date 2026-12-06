"""The map in the theme's colours: OpenFreeMap's style ("liberty", vector tiles of OpenStreetMap's data in the
OpenMapTiles schema) with every colour taken from the bar's theme, by what each layer draws.

  recolour(style, colours) → the style, recoloured (a new dict; the one fetched is left as it was)

colours: the theme's roles as "#rrggbb": bg, text, textDim, textSoft, blue, green, yellow, orange (the
others fall back to these); "flip": "light" or "dark" makes those colours over into that kind (a scheme
without a light or dark variant of its own: flipped(), below). Everything is a mix of the background with a colour of the theme, so a dark
theme gets a dark map and a light one a light map, without a rule for each:
  water: towards blue · woods, grass, parks: towards green · big roads: orange, yellow · the rest of the
  roads, buildings, land: shades between background and text · labels: the theme's text colours, a halo
  of the background. The shaded relief at low zoom is left out (its own colours can't follow a theme).
Standard library only.
"""
import colorsys
import copy
import re


def _rgb(c):
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    """a towards b by t (0: a, 1: b), as "#rrggbb"."""
    x, y = _rgb(a), _rgb(b)
    return "#%02x%02x%02x" % tuple(round(x[i] + (y[i] - x[i]) * t) for i in range(3))


def _lightness(c):
    return colorsys.rgb_to_hls(*(v / 255 for v in _rgb(c)))


def _hls(h, l, s):
    return "#%02x%02x%02x" % tuple(round(v * 255) for v in colorsys.hls_to_rgb(h, min(max(l, 0), 1), s))


def flipped(c, want):
    """The theme's colours made over into a light or a dark map ("light", "dark"), keeping each colour's
    hue: the background and the text trade lightness (a dark #2d353b turns a pale grey), the hues darker
    on light, lighter on dark, so they stand out from the new background either way. Colours already of
    that kind stay near what they are."""
    light = want == "light"
    out = {}
    for k, v in c.items():
        if not (isinstance(v, str) and re.fullmatch(r"#[0-9a-fA-F]{6}", v)):
            continue
        h, l, s = _lightness(v)
        if k in ("bg", "text", "textDim", "textSoft"):
            if (l > 0.5) != (light == (k == "bg")):     # (already that kind: as it is)
                l = 1 - l
            # (each at the contrast a scheme's own variant has; the greys stay greyish)
            lo, hi = {"bg": ((0.93, 0.97), (0.11, 0.16)), "text": ((0, 0.3), (0.75, 1))}.get(k, ((0, 0.45), (0.55, 1)))[0 if light else 1]
            l, s = min(max(l, lo), hi), min(s, 0.25)
        else:
            moved = min(l, 0.42) if light else max(l, 0.62)
            l, s = moved, (min(s, 0.55) if moved != l else s)      # (lighter, not neon)
        out[k] = _hls(h, l, s)
    return out


def palette(c):
    """The colours the map uses, from the theme's roles."""
    if c.get("flip") in ("light", "dark"):
        c = flipped(c, c["flip"])
    bg, text = c["bg"], c["text"]
    blue, green = c.get("blue", text), c.get("green", text)
    yellow, orange = c.get("yellow", text), c.get("orange", c.get("yellow", text))
    return {
        "background": bg,
        "land": mix(bg, text, 0.03),          # built-up land, residential
        "landuse": mix(bg, text, 0.07),       # schools, hospitals, industry: a shade apart
        "wood": mix(bg, green, 0.24),
        "grass": mix(bg, green, 0.15),
        "park": mix(bg, green, 0.19),
        "ice": mix(bg, text, 0.10),
        "water": mix(bg, blue, 0.38),
        "waterLine": mix(bg, blue, 0.50),
        "building": mix(bg, text, 0.12),
        "aeroway": mix(bg, text, 0.15),
        "boundary": mix(bg, text, 0.35),
        "casing": mix(bg, text, 0.30),
        "motorway": mix(bg, orange, 0.62),
        "major": mix(bg, yellow, 0.50),       # trunk, primary
        "middle": mix(bg, yellow, 0.30),      # secondary, tertiary
        "minor": mix(bg, text, 0.22),         # streets, service roads
        "path": mix(bg, text, 0.32),
        "rail": mix(bg, text, 0.40),
        "tunnel": mix(bg, text, 0.14),
        "label": text,
        "labelRoad": c.get("textDim", text),
        "labelPoi": c.get("textSoft", text),
        "labelWater": mix(blue, text, 0.35),
        "halo": bg,
    }


def _road(lid):
    """A road layer's colour, by its name in liberty (road_motorway, bridge_trunk_primary_casing, …)."""
    if "casing" in lid:
        return "casing"
    if lid.startswith("tunnel"):
        return "tunnel"
    for key, role in (("motorway", "motorway"), ("trunk", "major"), ("primary", "major"),
                      ("secondary", "middle"), ("tertiary", "middle"), ("rail", "rail"), ("transit", "rail"),
                      ("path", "path"), ("pedestrian", "path"), ("track", "path"), ("ferry", "waterLine")):
        if key in lid:
            return role
    return "minor"


def role(layer):
    """Which of the palette's colours a layer is drawn in; None: left out."""
    t, sl, lid = layer.get("type"), layer.get("source-layer", ""), layer.get("id", "")
    if t == "raster" or t == "hillshade":
        return None
    if t == "background":
        return "background"
    if t == "symbol":
        if sl in ("water_name", "waterway"):
            return "labelWater"
        if sl in ("transportation_name", "transportation"):
            return "labelRoad"
        if sl in ("poi", "aerodrome_label", "mountain_peak"):
            return "labelPoi"
        return "label"
    if sl in ("water",):
        return "water"
    if sl == "waterway":
        return "waterLine"
    if sl == "landcover":
        if re.search(r"wood|forest", lid):
            return "wood"
        if re.search(r"ice|glacier|snow", lid):
            return "ice"
        if re.search(r"sand|beach|rock", lid):
            return "landuse"
        return "grass"
    if sl == "park":
        return "park"
    if sl == "landuse":
        if re.search(r"cemetery|grass|pitch|park", lid):
            return "grass"
        if "residential" in lid:
            return "land"
        return "landuse"
    if sl == "building":
        return "building"
    if sl == "aeroway":
        return "aeroway"
    if sl == "boundary":
        return "boundary"
    if sl == "transportation":
        return _road(lid)
    return "landuse"


def recolour(style, colours):
    pal = palette(colours)
    s = copy.deepcopy(style)
    layers = []
    for layer in s.get("layers", []):
        r = role(layer)
        if r is None:
            continue
        paint = layer.setdefault("paint", {})
        if layer.get("type") == "symbol":
            if "text-field" in layer.get("layout", {}):
                paint["text-color"] = pal[r]
                paint["text-halo-color"] = pal["halo"]
                paint["text-halo-width"] = max(paint.get("text-halo-width", 1) if isinstance(paint.get("text-halo-width", 1), (int, float)) else 1, 1.2)
        else:
            paint.pop("fill-pattern", None)        # (a picture: wetland, scrub; a plain colour instead)
            for k in list(paint):
                if k.endswith("-color"):
                    # (an outline a shade off its fill: buildings and land keep their edges)
                    paint[k] = mix(pal[r], pal["label"], 0.08) if k == "fill-outline-color" else pal[r]
            prop = {"background": "background-color", "fill": "fill-color", "line": "line-color",
                    "fill-extrusion": "fill-extrusion-color"}.get(layer.get("type"))
            if prop:
                paint[prop] = pal[r]
        layers.append(layer)
    s["layers"] = layers
    # (the relief's source with it)
    s.get("sources", {}).pop("ne2_shaded", None)
    return s
