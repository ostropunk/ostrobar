#!/usr/bin/env python3
"""Routes between two points, for whatever in the bar needs one (the map's routes, the calendar's
"leave in time"). Standard library only, never crashes: prints one JSON object ({"ok": false,
"error": "…"} on failure).

  routes.py route --from LAT,LON --to LAT,LON --mode car|bike|walk|transit [--arrive ISO-TIME] [--lang sv]

--arrive: be there by then (public transport: the last trip that makes it; car, bike, on foot: the
same route, so the start is that time less its duration).

  valhalla   valhalla1.openstreetmap.de (FOSSGIS): routes by car, bike and on foot, turn by turn
  transitous api.transitous.org: public transport (open-source, non-commercial use; credits shown)
Every request names the app and where its makers can be reached (elements/identity.json), as their
terms ask, and nothing about you but the route's two ends (and the time).

A route: {"mode", "distance" (m), "duration" (s), "shape": [[lat, lon], …], "steps": [{"text",
"distance", "duration"}], "legs" (transit: [{"mode", "line", "from", "to", "start", "end", "colour",
"headsign"}]), "start", "end" (transit, or with --arrive: ISO times), "credits": [{"text", "url"}]}.
"""
import argparse
import datetime as dt
import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import web  # noqa: E402  (the requests: elements/scripts/web.py)
from identity import user_agent  # noqa: E402
from places import OSM, CONTACT, point, out  # noqa: E402

VERSION = "0.1"
USER_AGENT = user_agent("routes", VERSION)


def get(url, params=None, agent=USER_AGENT):
    return web.get_json(url, params, agent=agent)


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


VALHALLA_COSTING = {"car": "auto", "bike": "bicycle", "walk": "pedestrian"}
VALHALLA_LANGS = {"sv": "sv-SE", "da": "da-DK", "nb": "nb-NO", "fi": "fi-FI", "de": "de-DE", "fr": "fr-FR", "it": "it-IT",
                  "es": "es-ES", "pt": "pt-PT", "pl": "pl-PL", "ro": "ro-RO", "ja": "ja-JP", "en": "en-US"}


def iso(t):
    return t.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def valhalla(a, b, mode, lang="", arrive=None, agent=USER_AGENT):
    req = {"locations": [{"lat": a[0], "lon": a[1]}, {"lat": b[0], "lon": b[1]}], "costing": VALHALLA_COSTING[mode],
           "units": "kilometers", "language": VALHALLA_LANGS.get(lang, "en-US")}
    d = get("https://valhalla1.openstreetmap.de/route", {"json": json.dumps(req, separators=(",", ":"))}, agent)
    trip = d.get("trip") or {}
    shape, steps = [], []
    for leg in trip.get("legs", []):
        shape += polyline(leg.get("shape", ""), 6)
        steps += [{"text": m.get("instruction", ""), "distance": round(m.get("length", 0) * 1000), "duration": round(m.get("time", 0))}
                  for m in leg.get("maneuvers", [])]
    s = trip.get("summary", {})
    r = {"mode": mode, "distance": round(s.get("length", 0) * 1000), "duration": round(s.get("time", 0)), "shape": shape,
         "steps": steps, "legs": [], "credits": [OSM, {"text": "Routes: Valhalla (FOSSGIS)", "url": "https://valhalla1.openstreetmap.de/"}]}
    if arrive and shape:
        r["start"], r["end"] = iso(arrive - dt.timedelta(seconds=r["duration"])), iso(arrive)
    return r


def transitous(a, b, lang="", arrive=None, agent=USER_AGENT):
    if not CONTACT:
        raise RuntimeError("Transitous wants a contact page in elements/identity.json")
    q = {"fromPlace": f"{a[0]},{a[1]}", "toPlace": f"{b[0]},{b[1]}", **({"language": lang} if lang else {})}
    if arrive:
        q.update(time=iso(arrive), arriveBy="true")
    d = get("https://api.transitous.org/api/v6/plan", q, agent)
    its = d.get("itineraries") or []
    if arrive:                                  # the last one that's there in time (they come earliest first)
        by = iso(arrive)
        its = sorted((i for i in its if i.get("endTime", "") <= by), key=lambda i: i.get("startTime", ""), reverse=True)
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


def route(frm, to, mode, lang="", arrive=None, agent=USER_AGENT):
    """frm, to: (lat, lon); arrive: an aware datetime or None."""
    return transitous(frm, to, lang, arrive, agent) if mode == "transit" else valhalla(frm, to, mode, lang, arrive, agent)


def when(s):
    """An ISO time ('2026-12-07T09:00:00+01:00', '…Z') → an aware datetime (no zone: this computer's)."""
    t = dt.datetime.fromisoformat(s.replace("Z", "+00:00"))
    return t if t.tzinfo else t.astimezone()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["route"])
    ap.add_argument("--from", dest="frm", default="")
    ap.add_argument("--to", default="")
    ap.add_argument("--mode", default="car", choices=["car", "bike", "walk", "transit"])
    ap.add_argument("--arrive", default="")
    ap.add_argument("--lang", default="")
    a = ap.parse_args()
    try:
        out(ok=True, route=route(point(a.frm), point(a.to), a.mode, a.lang.split("_")[0][:2].lower(),
                                 when(a.arrive) if a.arrive else None))
    except Exception as e:                      # (never a crash: the asker says what went wrong)
        out(ok=False, error=f"{type(e).__name__}: {e}"[:300])


if __name__ == "__main__":
    main()
