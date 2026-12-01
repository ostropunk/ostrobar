#!/usr/bin/env python3
"""Map data for ostrobar's atlas pill (the map): places found, and routes. Standard library only, never crashes:
every command prints one JSON object ({"ok": false, "error": "…"} on failure).

  atlas.py search --q "drottninggatan 1" [--near LAT,LON] [--lang sv]    places as you type (Photon)
  atlas.py lookup --q "Riksdagen"                                         one search (Nominatim)
  atlas.py reverse --at LAT,LON [--lang sv]                               what's there (Nominatim)
  atlas.py route --from LAT,LON --to LAT,LON --mode car|bike|walk|transit [--lang sv]

Each service is a choice (config.json "atlas": "search", "lookup", "routing", "transit"); the ones here:
  photon     photon.komoot.io: OpenStreetMap data, made for search as you type; fair use
  nominatim  nominatim.openstreetmap.org: at most one request a second, no search as you type (its
             usage policy), so it's for single lookups; this waits between requests
  valhalla   valhalla1.openstreetmap.de (FOSSGIS): routes by car, bike and on foot, turn by turn
  transitous api.transitous.org: public transport (open-source, non-commercial use; credits shown)
Every request names the app and where its makers can be reached (elements/identity.json), as their
terms ask, and nothing about you but the text searched or the points of the route. Searches and
"what's here" are cached for a day (~/.cache/ostrobar/atlas/): asked again, they aren't sent again.

Places: [{"lat", "lon", "name", "detail"}]. A route: {"mode", "distance" (m), "duration" (s),
"shape": [[lat, lon], …], "steps": [{"text", "distance", "duration"}], "legs" (transit: [{"mode",
"line", "from", "to", "start", "end", "colour"}]), "credits": [{"text", "url"}]}.
"""
import argparse
import hashlib
import importlib.util
import json
import os
import pathlib
import sys
import time
import urllib.parse
import urllib.request

TIMEOUT = 15
VERSION = "0.1"
CACHE = pathlib.Path(os.environ.get("XDG_CACHE_HOME") or pathlib.Path.home() / ".cache") / "ostrobar" / "atlas"
OSM = {"text": "© OpenStreetMap contributors", "url": "https://www.openstreetmap.org/copyright"}


def _identity():
    f = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts" / "identity.py"
    spec = importlib.util.spec_from_file_location("identity", f)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


USER_AGENT = _identity().user_agent("atlas", VERSION)
CONTACT = _identity().identity()[1]


def out(**o):
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def get(url, params=None, cache=False, wait=0.0):
    """GET → the JSON answer. cache: kept a day; wait: at least that long since the last request to
    this host (a service's rate limit)."""
    if params:
        url += "?" + urllib.parse.urlencode(params)
    key = CACHE / (hashlib.sha256(url.encode()).hexdigest()[:32] + ".json")
    if cache and key.exists() and time.time() - key.stat().st_mtime < 86400:
        try:
            return json.loads(key.read_text())
        except ValueError:
            pass
    if wait:
        stamp = CACHE / ("last-" + urllib.parse.urlparse(url).hostname)
        CACHE.mkdir(parents=True, exist_ok=True)
        try:
            left = wait - (time.time() - stamp.stat().st_mtime)
            if left > 0:
                time.sleep(min(left, wait))
        except OSError:
            pass
        stamp.touch()
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
        data = json.loads(r.read().decode("utf-8"))
    if cache:
        CACHE.mkdir(parents=True, exist_ok=True)
        key.write_text(json.dumps(data))
    return data


def point(s):
    """'59.33,18.06' → (lat, lon), checked."""
    lat, lon = (float(x) for x in s.split(","))
    if not (-90 <= lat <= 90 and -180 <= lon <= 180):
        raise ValueError("not a place")
    return lat, lon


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


# ───────────────────────── places ─────────────────────────
def photon(q, near=None, lang=""):
    params = {"q": q, "limit": 8}
    if lang in ("de", "en", "fr"):                  # (Photon's languages; otherwise the places' own names)
        params["lang"] = lang
    if near:
        params["lat"], params["lon"] = near
    d = get("https://photon.komoot.io/api/", params, cache=True)
    places = []
    for f in d.get("features", []):
        p, (lon, lat) = f.get("properties", {}), f.get("geometry", {}).get("coordinates", [0, 0])
        street = " ".join(x for x in (p.get("street"), p.get("housenumber")) if x)
        name = p.get("name") or street or p.get("city") or ""
        detail = ", ".join(x for x in (street if p.get("name") else "", p.get("postcode"), p.get("city") or p.get("county"),
                                         p.get("country")) if x)
        if name:
            places.append({"lat": lat, "lon": lon, "name": name, "detail": detail})
    return places


def nominatim_search(q, lang=""):
    d = get("https://nominatim.openstreetmap.org/search", {"q": q, "format": "jsonv2", "limit": 8,
            **({"accept-language": lang} if lang else {})}, cache=True, wait=1.1)
    return [{"lat": float(x["lat"]), "lon": float(x["lon"]), "name": x.get("name") or x.get("display_name", "").split(",")[0],
             "detail": ", ".join(x.get("display_name", "").split(", ")[1:4])} for x in d]


def nominatim_reverse(lat, lon, lang=""):
    d = get("https://nominatim.openstreetmap.org/reverse", {"lat": lat, "lon": lon, "format": "jsonv2", "zoom": 18,
            **({"accept-language": lang} if lang else {})}, cache=True, wait=1.1)
    if "error" in d:
        return []
    a = d.get("address", {})
    street = " ".join(x for x in (a.get("road"), a.get("house_number")) if x)
    name = d.get("name") or street or d.get("display_name", "").split(",")[0]
    return [{"lat": lat, "lon": lon, "name": name,
             "detail": ", ".join(x for x in (street if d.get("name") else "", a.get("city") or a.get("town") or a.get("village"),
                                             a.get("country")) if x)}]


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
        if a.command == "search":
            q = a.q.strip()[:200]
            out(ok=True, places=photon(q, point(a.near) if a.near else None, lang) if len(q) >= 3 else [],
                credits=[OSM, {"text": "Search: Photon (komoot)", "url": "https://photon.komoot.io/"}])
        if a.command == "lookup":
            out(ok=True, places=nominatim_search(a.q.strip()[:200], lang),
                credits=[OSM, {"text": "Search: Nominatim", "url": "https://nominatim.org/"}])
        if a.command == "reverse":
            lat, lon = point(a.at)
            out(ok=True, places=nominatim_reverse(lat, lon, lang), credits=[OSM])
        if a.command == "route":
            f, t = point(a.frm), point(a.to)
            out(ok=True, route=transitous(f, t, lang) if a.mode == "transit" else valhalla(f, t, a.mode, lang))
    except Exception as e:                      # (never a crash: the pill says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
