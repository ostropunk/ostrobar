#!/usr/bin/env python3
"""Map data for ostrobar's atlas pill (the map): places found, and routes. Standard library only, never crashes:
every command prints one JSON object ({"ok": false, "error": "…"} on failure).

  atlas.py search --q "drottninggatan 1" [--near LAT,LON] [--lang sv]    places as you type (Photon)
  atlas.py lookup --q "Riksdagen"                                         one search (Nominatim)
  atlas.py reverse --at LAT,LON [--lang sv]                               what's there (Nominatim)
  atlas.py route --from LAT,LON --to LAT,LON --mode car|bike|walk|transit [--lang sv]
  atlas.py style --colors '{"bg": "#2d353b", "text": "#d3c6aa", …}'          the map in these colours

style: OpenFreeMap's style (fetched at most once a week, kept in ~/.cache/ostrobar/atlas/), recoloured by
mapstyle.py, written beside it as style-<colours>.json: {"ok": true, "path": "…"}. Without the internet it
uses the one kept; the last few colourings are kept, older ones removed.

The work is the bar's: places from elements/scripts/places.py (Photon, Nominatim), routes from
elements/scripts/routes.py (Valhalla, Transitous); they say which services, why, and the shapes
of what comes back. Requests from here name the map ("ostrobar-atlas").
"""
import argparse
import hashlib
import importlib.util
import json
import os
import pathlib
import sys
import time
import urllib.request
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts"))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)


def _load(name):
    folder = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts"
    sys.path.insert(0, str(folder))             # (routes.py imports places.py)
    spec = importlib.util.spec_from_file_location(name, folder / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


places, routes = _load("places"), _load("routes")
AGENT = places.user_agent("atlas", "0.1")

_spec = importlib.util.spec_from_file_location("mapstyle", pathlib.Path(__file__).resolve().parent / "mapstyle.py")
mapstyle = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mapstyle)

STYLE_URL = "https://tiles.openfreemap.org/styles/liberty"
CACHE = paths.cache() / "atlas"
WEEK = 7 * 86400


def style(colours):
    """The map's style in these colours, as a file: its path."""
    if not isinstance(colours, dict) or not all(isinstance(colours.get(k), str) and len(colours[k]) == 7
                                                 for k in ("bg", "text")):
        raise ValueError("colours: bg and text as #rrggbb at least")
    CACHE.mkdir(parents=True, exist_ok=True)
    base = CACHE / "liberty.json"
    if not base.exists() or time.time() - base.stat().st_mtime > WEEK:
        try:
            req = urllib.request.Request(STYLE_URL, headers={"User-Agent": AGENT, "Accept": "application/json"})
            with urllib.request.urlopen(req, timeout=20) as r:
                fetched = json.loads(r.read().decode("utf-8"))
            if not isinstance(fetched.get("layers"), list):
                raise ValueError("not a map style")
            base.write_text(json.dumps(fetched))
        except Exception:
            if not base.exists():                # (none kept either: the map stays as OpenStreetMap's tiles)
                raise
    text = base.read_text()
    key = hashlib.sha256((json.dumps(colours, sort_keys=True) + text).encode()).hexdigest()[:16]
    path = CACHE / f"style-{key}.json"
    if not path.exists():
        path.write_text(json.dumps(mapstyle.recolour(json.loads(text), colours)))
        old = sorted(CACHE.glob("style-*.json"), key=lambda f: f.stat().st_mtime, reverse=True)
        for f in old[4:]:                         # (the last few kept: a theme switched back and forth)
            f.unlink(missing_ok=True)
    return str(path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["search", "lookup", "reverse", "route", "style"])
    ap.add_argument("--colors", default="")
    ap.add_argument("--q", default="")
    ap.add_argument("--near", default="")
    ap.add_argument("--at", default="")
    ap.add_argument("--from", dest="frm", default="")
    ap.add_argument("--to", default="")
    ap.add_argument("--mode", default="car", choices=["car", "bike", "walk", "transit"])
    ap.add_argument("--lang", default="")
    a = ap.parse_args()
    lang = a.lang.split("_")[0][:2].lower()
    point, out = places.point, places.out
    try:
        if a.command in ("search", "lookup", "reverse"):
            p, c = (places.search(a.q, point(a.near) if a.near else None, lang) if a.command == "search"
                    else places.lookup(a.q, lang) if a.command == "lookup" else places.reverse(a.at, lang))
            out(ok=True, places=p, credits=c)
        if a.command == "style":
            out(ok=True, path=style(json.loads(a.colors or "{}")))
        if a.command == "route":
            out(ok=True, route=routes.route(point(a.frm), point(a.to), a.mode, lang, None, AGENT))
    except Exception as e:                      # (never a crash: the pill says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
