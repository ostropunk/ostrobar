#!/usr/bin/env python3
"""Places by name, and what's at a point: for whatever in the bar needs one (the map's search, an
event's place in the calendar). Standard library only, never crashes: every command prints one JSON
object ({"ok": false, "error": "…"} on failure).

  places.py search --q "drottninggatan 1" [--near LAT,LON] [--lang sv]   places as you type (Photon)
  places.py lookup --q "Riksdagen" [--lang sv]                            one search (Nominatim)
  places.py reverse --at LAT,LON [--lang sv]                              what's there (Nominatim)

  photon     photon.komoot.io: OpenStreetMap data, made for search as you type; fair use
  nominatim  nominatim.openstreetmap.org: at most one request a second, no search as you type (its
             usage policy), so it's for single lookups; this waits between requests
Every request names the app and where its makers can be reached (elements/identity.json), as their
terms ask, and nothing about you but the text searched. Answers are cached for a day
(~/.cache/ostrobar/places/): asked again, they aren't sent again.

Places: [{"lat", "lon", "name", "detail"}], the best first; "credits": what the services ask to be
shown. A script run with python -I loads this by its file (atlas.py's _places()).
"""
import argparse
import hashlib
import json
import os
import pathlib
import sys
import time
import urllib.parse
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from identity import identity, user_agent  # noqa: E402

TIMEOUT = 15
VERSION = "0.1"
CACHE = pathlib.Path(os.environ.get("XDG_CACHE_HOME") or pathlib.Path.home() / ".cache") / "ostrobar" / "places"
OSM = {"text": "© OpenStreetMap contributors", "url": "https://www.openstreetmap.org/copyright"}
USER_AGENT = user_agent("places", VERSION)
CONTACT = identity()[1]


def out(**o):
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def tidy():
    """Answers older than a day: deleted (they'd never be used again, and they say what you searched)."""
    now = time.time()
    for p in CACHE.glob("*.json"):
        try:
            if now - p.stat().st_mtime > 86400:
                p.unlink()
        except OSError:
            pass


def get(url, params=None, cache=False, wait=0.0, agent=USER_AGENT):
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
    req = urllib.request.Request(url, headers={"User-Agent": agent, "Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
        data = json.loads(r.read().decode("utf-8"))
    if cache:
        CACHE.mkdir(parents=True, exist_ok=True)
        tidy()
        key.write_text(json.dumps(data))
    return data


def point(s):
    """'59.33,18.06' → (lat, lon), checked."""
    lat, lon = (float(x) for x in s.split(","))
    if not (-90 <= lat <= 90 and -180 <= lon <= 180):
        raise ValueError("not a place")
    return lat, lon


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


def search(q, near=None, lang=""):
    """→ (places, credits): as you type, from 3 letters."""
    q = q.strip()[:200]
    return (photon(q, near, lang) if len(q) >= 3 else []), [OSM, {"text": "Search: Photon (komoot)", "url": "https://photon.komoot.io/"}]


def lookup(q, lang=""):
    return nominatim_search(q.strip()[:200], lang), [OSM, {"text": "Search: Nominatim", "url": "https://nominatim.org/"}]


def reverse(at, lang=""):
    lat, lon = point(at)
    return nominatim_reverse(lat, lon, lang), [OSM]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["search", "lookup", "reverse"])
    ap.add_argument("--q", default="")
    ap.add_argument("--near", default="")
    ap.add_argument("--at", default="")
    ap.add_argument("--lang", default="")
    a = ap.parse_args()
    lang = a.lang.split("_")[0][:2].lower()
    try:
        if a.command == "search":
            places, credits = search(a.q, point(a.near) if a.near else None, lang)
        elif a.command == "lookup":
            places, credits = lookup(a.q, lang)
        else:
            places, credits = reverse(a.at, lang)
        out(ok=True, places=places, credits=credits)
    except Exception as e:                      # (never a crash: the asker says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
