"""Norway: departures, stops and trips (realtime) from Entur, the national journey planner. No key.

Its terms (https://developer.entur.no/terms-of-service): the open APIs are under the Norwegian
Licence for Open Government Data (NLOD): free to reuse, credit Entur. Every request names the
app in an ET-Client-Name header, "<organisation>-<application>", which must be real: so it
"identify"s (the name and page in elements/identity.json; off without a page). No secrets
here: only the open endpoints. A stop's "id" and "tripId" are both its NSR stop-place id.
Loaded by ../departures.py, which gives it get() and journeys().
"""
import datetime as dt
import json
import zlib

GRAPHQL = "https://api.entur.io/journey-planner/v3/graphql"
GEOCODER = "https://api.entur.io/geocoder/v1/autocomplete"
CLIENT = {"ET-Client-Name": f"{globals().get('APP', 'ostrobar')}-departures"}   # (APP: departures.py)
INFO = {
    "name": "Entur",
    "credits": [{"text": "Data: Entur (NLOD)", "url": "https://data.norge.no/nlod/no/2.0"}],
    "identify": True,
    "refresh": {"open": 30, "near": 60, "far": 180},
}

MODES = {"metro": "METRO", "rail": "TRAIN", "tram": "TRAM", "bus": "BUS", "coach": "BUS", "water": "SHIP",
         "funicular": "TRAM", "cableway": "TRAM"}


def ms(s):
    """'2026-11-22T00:16:00+01:00' → epoch ms."""
    return int(dt.datetime.fromisoformat(s).timestamp() * 1000) if s else 0


def colour(c):
    return "#" + c.lower() if c and len(c) == 6 else ""


def query(q, variables):
    req = {"query": q, "variables": variables}
    d = post_json(GRAPHQL, req)
    if d.get("errors"):
        raise RuntimeError(d["errors"][0].get("message", "GraphQL error"))
    return d.get("data") or {}


def post_json(url, body):
    """POST a JSON body (GraphQL), with Entur's client header."""
    import urllib.request
    req = urllib.request.Request(url, data=json.dumps(body).encode(), method="POST",
                                 headers={"Content-Type": "application/json", "User-Agent": USER_AGENT, **CLIENT})
    with urllib.request.urlopen(req, timeout=12) as r:
        return json.loads(r.read().decode("utf-8"))


DEPARTURES = """
query ($id: String!) {
  stopPlace(id: $id) {
    name
    situations { summary { value } }
    estimatedCalls(timeRange: 7200, numberOfDepartures: 30) {
      realtime cancellation aimedDepartureTime expectedDepartureTime
      destinationDisplay { frontText }
      quay { publicCode }
      situations { summary { value } }
      serviceJourney { journeyPattern { directionType } line { publicCode transportMode presentation { colour textColour } } }
    }
  }
}"""


def texts(situations):
    return [s["summary"][0]["value"].strip() for s in (situations or []) if s.get("summary") and s["summary"][0].get("value")]


def departures(stop):
    sp = query(DEPARTURES, {"id": stop}).get("stopPlace") or {}
    stop_alerts = texts(sp.get("situations"))
    deps, dirs = [], {}
    for c in sp.get("estimatedCalls", []):
        sj = c.get("serviceJourney") or {}
        ln = sj.get("line") or {}
        pres = ln.get("presentation") or {}
        to = (c.get("destinationDisplay") or {}).get("frontText", "")
        dtype = (sj.get("journeyPattern") or {}).get("directionType") or ""
        code = {"outbound": 1, "inbound": 2}.get(dtype) or 10 + zlib.crc32(to.encode()) % 1000000
        dirs.setdefault(code, to)
        sched, exp = ms(c.get("aimedDepartureTime")), ms(c.get("expectedDepartureTime") or c.get("aimedDepartureTime"))
        deps.append({
            "line": ln.get("publicCode") or "",
            "mode": MODES.get(ln.get("transportMode", ""), ""),
            "color": colour(pres.get("colour")),
            "textColor": colour(pres.get("textColour")),
            "group": "",
            "destination": to,
            "direction": code,
            "directionName": to,
            "scheduled": sched,
            "expected": exp,
            "delay": round((exp - sched) / 60000) if c.get("realtime") else 0,
            "cancelled": bool(c.get("cancellation")),
            "state": "EXPECTED" if c.get("realtime") else "SCHEDULED",
            "platform": (c.get("quay") or {}).get("publicCode") or "",
            "deviations": [m for m in texts(c.get("situations")) if m not in stop_alerts],
        })
    deps.sort(key=lambda z: z["expected"])
    return {"stopName": sp.get("name", ""), "departures": deps,
            "directions": [{"code": k, "name": v} for k, v in sorted(dirs.items())], "stopDeviations": stop_alerts}


def search(query_text):
    d = get(GEOCODER, {"text": query_text, "size": 8, "layers": "venue", "lang": "no"}, headers=CLIENT)
    res = []
    for f in d.get("features", []):
        p = f.get("properties") or {}
        if not str(p.get("id", "")).startswith("NSR:StopPlace"):
            continue
        cats = p.get("category") or []
        modes = sorted({"TRAIN" if "rail" in c.lower() else "METRO" if "metro" in c.lower() else "TRAM" if "tram" in c.lower()
                        else "SHIP" if "ferry" in c.lower() or "harbour" in c.lower() else "BUS" if "bus" in c.lower() else ""
                        for c in cats} - {""})
        res.append({"name": p.get("name", ""), "locality": p.get("locality") or p.get("county") or "",
                    "id": p["id"], "tripId": p["id"], "modes": modes})
    return res


TRIP = """
query ($from: Location!, $to: Location!, $when: DateTime, $arriveBy: Boolean) {
  trip(from: $from, to: $to, dateTime: $when, arriveBy: $arriveBy, numTripPatterns: 3) {
    tripPatterns {
      legs {
        mode realtime aimedStartTime expectedStartTime expectedEndTime
        fromPlace { name } toPlace { name }
        line { publicCode presentation { colour } }
        pointsOnLink { points }
      }
    }
  }
}"""


def trip(origin, dest, when=None, mode="dep"):
    # (a place: its coordinates, which the planner walks from)
    to = {"coordinates": {"latitude": dest["lat"], "longitude": dest["lon"]}, "name": dest["name"] or None} \
        if isinstance(dest, dict) else {"place": dest}
    variables = {"from": {"place": origin}, "to": to}
    target = None
    if when:
        t = dt.datetime.strptime(when, "%Y%m%d%H%M").astimezone()
        target = t.timestamp() * 1000
        variables.update({"when": t.isoformat(), "arriveBy": mode == "arr"})
    patterns = (query(TRIP, variables).get("trip") or {}).get("tripPatterns", [])
    found = []
    for p in patterns:
        legs = []
        for L in p.get("legs", []):
            walk = L.get("mode") in ("foot", "bicycle", "car")
            ln = L.get("line") or {}
            start, sched = ms(L.get("expectedStartTime")), ms(L.get("aimedStartTime"))
            legs.append({
                "walk": walk,
                "line": "" if walk else ln.get("publicCode") or "",
                "mode": "" if walk else MODES.get(L.get("mode", ""), ""),
                "color": "" if walk else colour((ln.get("presentation") or {}).get("colour")),
                "from": (L.get("fromPlace") or {}).get("name", ""),
                "to": (L.get("toPlace") or {}).get("name", ""),
                "dep": start,
                "arr": ms(L.get("expectedEndTime")),
                "delay": round((start - sched) / 60000) if L.get("realtime") and sched else 0,
                "shape": thin(polyline((L.get("pointsOnLink") or {}).get("points") or "", 5)),
            })
        found.append(legs)
    return journeys(found, target, mode)
