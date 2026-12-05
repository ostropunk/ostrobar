"""Transitous (transitous.org): public transport in many countries, from the operators' open data
(GTFS, with realtime where they publish it), on MOTIS 2 (api.transitous.org). No key needed.

Its usage policy (https://transitous.org/api/): only for open-source, non-commercial projects that
are light on its resources; every request names the app, its version and a way of contact in the
User-Agent (departures.py does that, from elements/identity.json); a visible link to https://transitous.org/sources/
and the OpenStreetMap attribution. A volunteer service: polled gently (REFRESH).
A stop's "id" and "tripId" are both Transitous's stop id. Loaded by ../departures.py, which gives
it get() and journeys().
"""
import datetime as dt
import zlib

API = "https://api.transitous.org/api"
INFO = {
    "name": "Transitous",
    "credits": [{"text": "Data: Transitous", "url": "https://transitous.org/sources/"},
                {"text": "© OpenStreetMap contributors", "url": "https://www.openstreetmap.org/copyright"}],
    "identify": True,                         # needs a page in elements/identity.json (the policy's contact)
    "refresh": {"open": 60, "near": 120, "far": 300},    # seconds: card open, next one soon, otherwise
}

# MOTIS modes → the board's (as SL's: METRO, TRAIN, TRAM, BUS, SHIP)
MODES = {"SUBWAY": "METRO", "METRO": "METRO", "RAIL": "TRAIN", "SUBURBAN": "TRAIN", "REGIONAL_RAIL": "TRAIN",
         "REGIONAL_FAST_RAIL": "TRAIN", "LONG_DISTANCE": "TRAIN", "HIGHSPEED_RAIL": "TRAIN", "NIGHT_RAIL": "TRAIN",
         "TRAM": "TRAM", "FUNICULAR": "TRAM", "BUS": "BUS", "COACH": "BUS", "FERRY": "SHIP"}


def ms(s):
    """'2026-11-21T23:18:00Z' → epoch ms."""
    return int(dt.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() * 1000) if s else 0


def alerts(xs):
    return [(a.get("headerText") or a.get("descriptionText") or "").strip() for a in (xs or [])
            if a.get("headerText") or a.get("descriptionText")]


def colour(c):
    return "#" + c.lower() if c and len(c) == 6 else ""


def departures(stop):
    d = get(f"{API}/v6/stoptimes", {"stopId": stop, "n": 30, "withAlerts": "true"})
    deps, dirs, stop_name, stop_alerts = [], {}, "", []
    for s in d.get("stopTimes", []):
        p = s.get("place", {})
        stop_name = stop_name or p.get("name", "")
        sched, exp = ms(p.get("scheduledDeparture")), ms(p.get("departure") or p.get("scheduledDeparture"))
        # directions as SL numbers them: 1 and 2 (0 is "both" on the board)
        head = s.get("headsign") or s.get("tripTo", {}).get("name", "")
        if str(s.get("directionId", "")).isdigit():
            code = int(s["directionId"]) + 1
        else:   # no direction id in the data (Sweden's has none): a number from the headsign, the
                # same at every refresh, so a chosen direction stays chosen
            code = 10 + zlib.crc32(head.encode()) % 1000000
        dirs.setdefault(code, head)
        msgs = alerts(p.get("alerts"))
        deps.append({
            "line": s.get("routeShortName") or s.get("displayName") or s.get("tripShortName") or "",
            "mode": MODES.get(s.get("mode", ""), ""),
            "color": colour(s.get("routeColor")),
            "textColor": colour(s.get("routeTextColor")),
            "group": s.get("agencyName", ""),
            "destination": head,
            "direction": code,
            "directionName": head,
            "scheduled": sched,
            "expected": exp,
            "delay": round((exp - sched) / 60000) if sched and exp and s.get("realTime") else 0,
            "cancelled": bool(s.get("cancelled") or s.get("tripCancelled")),
            "state": "EXPECTED" if s.get("realTime") else "SCHEDULED",
            "platform": p.get("track") or p.get("scheduledTrack") or "",
            "deviations": msgs,
        })
        for m in msgs:          # the same alert on every departure: the stop's own
            if m not in stop_alerts and sum(m in x["deviations"] for x in deps) > 2:
                stop_alerts.append(m)
    for x in deps:
        x["deviations"] = [m for m in x["deviations"] if m not in stop_alerts]
    deps.sort(key=lambda z: z["expected"])
    return {"stopName": stop_name, "departures": deps,
            "directions": [{"code": k, "name": v} for k, v in sorted(dirs.items())],
            "stopDeviations": stop_alerts}


def search(query):
    res = []
    for m in get(f"{API}/v1/geocode", {"text": query, "type": "STOP"}):
        if m.get("type") != "STOP" or not m.get("id"):
            continue
        # the place it's in: the area MOTIS shows by default (admin level nearest 7: the municipality)
        areas = m.get("areas") or []
        place = next((a.get("name", "") for a in areas if a.get("default")), "") \
            or next((a.get("name", "") for a in sorted(areas, key=lambda a: abs(a.get("adminLevel", 0) - 7))), "")
        res.append({"name": m.get("name", ""), "locality": place,
                    "id": m["id"], "tripId": m["id"],
                    "modes": sorted({MODES.get(x, "") for x in (m.get("modes") or [])} - {""})})
        if len(res) >= 8:
            break
    return res


def trip(origin, dest, when=None, mode="dep"):
    # (a place: MOTIS takes "lat,lon" and walks from the nearest stops)
    to = f"{dest['lat']},{dest['lon']}" if isinstance(dest, dict) else dest
    params = {"fromPlace": origin, "toPlace": to, "numItineraries": 3, "detailedTransfers": "false"}
    target = None
    if when:
        t = dt.datetime.strptime(when, "%Y%m%d%H%M").astimezone()
        target = t.timestamp() * 1000
        params["time"] = t.isoformat()
        params["arriveBy"] = "true" if mode == "arr" else "false"
    d = get(f"{API}/v6/plan", params)
    found = []
    for it in d.get("itineraries", []):
        legs = []
        for L in it.get("legs", []):
            walk = L.get("mode") in ("WALK", "BIKE", "CAR", "RENTAL")
            start, sched = ms(L.get("startTime")), ms(L.get("scheduledStartTime"))
            legs.append({
                "walk": walk,
                "line": "" if walk else (L.get("routeShortName") or L.get("displayName") or L.get("tripShortName") or ""),
                "mode": "" if walk else MODES.get(L.get("mode", ""), ""),
                "color": "" if walk else colour(L.get("routeColor")),
                "from": (L.get("from") or {}).get("name", ""),
                "to": (L.get("to") or {}).get("name", ""),
                "dep": start,
                "arr": ms(L.get("endTime")),
                "delay": round((start - sched) / 60000) if L.get("realTime") and sched else 0,
                "shape": thin(polyline((L.get("legGeometry") or {}).get("points", ""),
                                       int((L.get("legGeometry") or {}).get("precision", 6)))),
            })
        found.append(legs)
    return journeys(found, target, mode)
