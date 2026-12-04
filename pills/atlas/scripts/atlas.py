#!/usr/bin/env python3
"""Map data for ostrobar's atlas pill (the map): places found, and routes. Standard library only, never crashes:
every command prints one JSON object ({"ok": false, "error": "…"} on failure).

  atlas.py search --q "drottninggatan 1" [--near LAT,LON] [--lang sv]    places as you type (Photon)
  atlas.py lookup --q "Riksdagen"                                         one search (Nominatim)
  atlas.py reverse --at LAT,LON [--lang sv]                               what's there (Nominatim)
  atlas.py route --from LAT,LON --to LAT,LON --mode car|bike|walk|transit [--lang sv]

Places (search, lookup, reverse) are the bar's: elements/scripts/places.py (Photon, Nominatim; it
says which and why, and caches them a day). Routes come from:
  valhalla   valhalla1.openstreetmap.de (FOSSGIS): routes by car, bike and on foot, turn by turn
  transitous api.transitous.org: public transport (open-source, non-commercial use; credits shown)
Every request names the app and where its makers can be reached (elements/identity.json), as their
terms ask, and nothing about you but the text searched or the points of the route.

Places: [{"lat", "lon", "name", "detail"}]. A route: {"mode", "distance" (m), "duration" (s),
"shape": [[lat, lon], …], "steps": [{"text", "distance", "duration"}], "legs" (transit: [{"mode",
"line", "from", "to", "start", "end", "colour"}]), "credits": [{"text", "url"}]}.
"""
import argparse
import importlib.util
import json
import pathlib


def _places():
    f = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts" / "places.py"
    spec = importlib.util.spec_from_file_location("places", f)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


places = _places()
VERSION = "0.1"
OSM, CONTACT, point, out = places.OSM, places.CONTACT, places.point, places.out
USER_AGENT = places.user_agent("atlas", VERSION)


def get(url, params=None):
    return places.get(url, params, agent=USER_AGENT)


def polyline(text, precision):
    """An encoded polyline (Google's format; Valhalla: precision 6) → [[lat, lon], …]."""
    out_, i, lat, lon, f = [], 0, 0, 0, 10 ** precision
    while i < len(text):
        vals = []
        for _ in range(2):
            shift = result = 0
            while True:
                b = ord(text[i]) - 63
                i += 1
                result |= (b & 0x1f) << shift
                shift += 5
                if b < 0x20:
                    break
            vals.append(~(result >> 1) if result & 1 else result >> 1)
        lat += vals[0]
        lon += vals[1]
        out_.append([round(lat / f, 6), round(lon / f, 6)])
    return out_


# ───────────────────────── routes ─────────────────────────
VALHALLA_COSTING = {"car": "auto", "bike": "bicycle", "walk": "pedestrian"}
VALHALLA_LANGS = {"sv": "sv-SE", "da": "da-DK", "nb": "nb-NO", "fi": "fi-FI", "de": "de-DE", "fr": "fr-FR", "it": "it-IT",
                  "es": "es-ES", "pt": "pt-PT", "pl": "pl-PL", "ro": "ro-RO", "ja": "ja-JP", "en": "en-US"}


def valhalla(a, b, mode, lang=""):
    req = {"locations": [{"lat": a[0], "lon": a[1]}, {"lat": b[0], "lon": b[1]}], "costing": VALHALLA_COSTING[mode],
           "units": "kilometers", "language": VALHALLA_LANGS.get(lang, "en-US")}
    d = get("https://valhalla1.openstreetmap.de/route", {"json": json.dumps(req, separators=(",", ":"))})
    trip = d.get("trip") or {}
    shape, steps = [], []
    for leg in trip.get("legs", []):
        shape += polyline(leg.get("shape", ""), 6)
        steps += [{"text": m.get("instruction", ""), "distance": round(m.get("length", 0) * 1000), "duration": round(m.get("time", 0))}
                  for m in leg.get("maneuvers", [])]
    s = trip.get("summary", {})
    return {"mode": mode, "distance": round(s.get("length", 0) * 1000), "duration": round(s.get("time", 0)), "shape": shape,
            "steps": steps, "legs": [], "credits": [OSM, {"text": "Routes: Valhalla (FOSSGIS)", "url": "https://valhalla1.openstreetmap.de/"}]}


def transitous(a, b, lang=""):
    if not CONTACT:
        raise RuntimeError("Transitous wants a contact page in elements/identity.json")
    d = get("https://api.transitous.org/api/v6/plan", {"fromPlace": f"{a[0]},{a[1]}", "toPlace": f"{b[0]},{b[1]}",
            **({"language": lang} if lang else {})})
    its = d.get("itineraries") or []
    if not its:
        return {"mode": "transit", "distance": 0, "duration": 0, "shape": [], "steps": [], "legs": [], "credits": []}
    it = its[0]
    shape, legs = [], []
    # (the two ends have no names of their own there: "START", "END"; the pill names them)
    end = lambda n: "" if n in ("START", "END") else n
    for leg in it.get("legs", []):
        g = leg.get("legGeometry") or {}
        if g.get("points"):
            shape += polyline(g["points"], int(g.get("precision", 6)))
        legs.append({"mode": leg.get("mode", ""), "line": leg.get("routeShortName") or leg.get("displayName") or "",
                     "from": end((leg.get("from") or {}).get("name", "")), "to": end((leg.get("to") or {}).get("name", "")),
                     "start": leg.get("startTime", ""), "end": leg.get("endTime", ""),
                     "colour": ("#" + leg["routeColor"].lower()) if leg.get("routeColor") else "",
                     "headsign": leg.get("headsign", "")})
    return {"mode": "transit", "distance": 0, "duration": round(it.get("duration", 0)), "shape": shape, "steps": [],
            "legs": legs, "start": it.get("startTime", ""), "end": it.get("endTime", ""),
            "credits": [{"text": "Data: Transitous", "url": "https://transitous.org/sources/"}, OSM]}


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
    try:
        if a.command in ("search", "lookup", "reverse"):
            p, c = (places.search(a.q, point(a.near) if a.near else None, lang) if a.command == "search"
                    else places.lookup(a.q, lang) if a.command == "lookup" else places.reverse(a.at, lang))
            out(ok=True, places=p, credits=c)
        if a.command == "route":
            f, t = point(a.frm), point(a.to)
            out(ok=True, route=transitous(f, t, lang) if a.mode == "transit" else valhalla(f, t, a.mode, lang))
    except Exception as e:                      # (never a crash: the pill says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
