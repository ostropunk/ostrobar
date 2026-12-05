#!/usr/bin/env python3
"""Map data for ostrobar's atlas pill (the map): places found, and routes. Standard library only, never crashes:
every command prints one JSON object ({"ok": false, "error": "…"} on failure).

  atlas.py search --q "drottninggatan 1" [--near LAT,LON] [--lang sv]    places as you type (Photon)
  atlas.py lookup --q "Riksdagen"                                         one search (Nominatim)
  atlas.py reverse --at LAT,LON [--lang sv]                               what's there (Nominatim)
  atlas.py route --from LAT,LON --to LAT,LON --mode car|bike|walk|transit [--lang sv]

The work is the bar's: places from elements/scripts/places.py (Photon, Nominatim), routes from
elements/scripts/routes.py (Valhalla, Transitous); they say which services, why, and the shapes
of what comes back. Requests from here name the map ("ostrobar-atlas").
"""
import argparse
import importlib.util
import pathlib
import sys


def _load(name):
    folder = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts"
    sys.path.insert(0, str(folder))             # (routes.py imports places.py)
    spec = importlib.util.spec_from_file_location(name, folder / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


places, routes = _load("places"), _load("routes")
AGENT = places.user_agent("atlas", "0.1")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["search", "lookup", "reverse", "route"])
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
        if a.command == "route":
            out(ok=True, route=routes.route(point(a.frm), point(a.to), a.mode, lang, None, AGENT))
    except Exception as e:                      # (never a crash: the pill says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
