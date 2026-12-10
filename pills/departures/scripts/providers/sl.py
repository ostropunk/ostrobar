"""SL, Stockholm's public transport: departures, stops and trips (realtime), no key needed.
transport.integration.sl.se/v1 (departures) and journeyplanner.integration.sl.se/v2 (stop-finder,
trips), Trafiklab's open SL APIs. A stop's "id" is its site number, its "tripId" the global id.
Loaded by ../departures.py, which gives it get() and journeys().
"""
import datetime as dt
from zoneinfo import ZoneInfo

STOCKHOLM = ZoneInfo("Europe/Stockholm")

# SL's terms on Trafiklab: say the data comes from Trafiklab.se, and link there
INFO = {
    "name": "SL",
    "credits": [{"text": "Based on information from Trafiklab.se (SL)", "url": "https://www.trafiklab.se/"}],
    "refresh": {"open": 30, "near": 60, "far": 180},     # seconds: card open, next one soon, otherwise
}

TRANSPORT = "https://transport.integration.sl.se/v1"
PLANNER = "https://journeyplanner.integration.sl.se/v2"

# journey planner product classes → transport modes used by the departures API
PRODUCT = {0: "TRAIN", 1: "TRAIN", 2: "METRO", 4: "TRAM", 5: "BUS", 7: "BUS", 9: "SHIP", 10: "TAXI"}
WALK_CLASSES = {99, 100, 107}


def look(mode, line):
    """The board's look colour for an SL line (pills/departures/themes): the tunnelbana's blue (10, 11),
    red (13, 14) and green (17–19) lines; the rest go by their kind of transport."""
    if mode != "METRO":
        return ""
    n = int(line) if str(line).isdigit() else 0
    return "metroBlue" if n in (10, 11) else "metroRed" if n in (13, 14) else "metroGreen"


def ms_local(s):
    """'2026-11-17T22:38:00' (Stockholm time, with no zone written) → epoch ms, whatever zone this
    computer is set to."""
    return int(dt.datetime.fromisoformat(s).replace(tzinfo=STOCKHOLM).timestamp() * 1000) if s else 0


def ms_utc(s):
    """'2026-11-17T21:18:00Z' → epoch ms."""
    return int(dt.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() * 1000) if s else 0


def messages(devs):
    return [d.get("message", "").strip() for d in (devs or []) if d.get("message")]


def departures(stop):
    d = get(f"{TRANSPORT}/sites/{int(stop)}/departures", {"forecast": 120})
    deps, dirs, stop_name = [], {}, ""
    for x in d.get("departures", []):
        line = x.get("line", {})
        sched, exp = ms_local(x.get("scheduled")), ms_local(x.get("expected") or x.get("scheduled"))
        state = (x.get("state") or "").upper()
        jstate = ((x.get("journey") or {}).get("state") or "").upper()
        stop_name = stop_name or (x.get("stop_area") or {}).get("name", "")
        code = x.get("direction_code", 0)
        dirs.setdefault(code, x.get("direction") or x.get("destination") or "")
        deps.append({
            "line": line.get("designation", ""),
            "mode": line.get("transport_mode", ""),
            "look": look(line.get("transport_mode", ""), line.get("designation", "")),
            "group": line.get("group_of_lines", ""),
            "destination": x.get("destination", ""),
            "direction": code,
            "directionName": x.get("direction") or x.get("destination", ""),   # this line's own name for it
            "scheduled": sched,
            "expected": exp,
            "delay": round((exp - sched) / 60000) if sched and exp else 0,
            "cancelled": "CANCEL" in state or "CANCEL" in jstate,
            "state": state,
            "platform": (x.get("stop_point") or {}).get("designation") or "",   # metro track, bus stand
            "deviations": messages(x.get("deviations")),
        })
    deps.sort(key=lambda z: z["expected"])
    return {"stopName": stop_name, "departures": deps,
            "directions": [{"code": k, "name": v} for k, v in sorted(dirs.items())],
            "stopDeviations": messages(d.get("stop_deviations"))}


def search(query):
    d = get(f"{PLANNER}/stop-finder", {"name_sf": query, "any_obj_filter_sf": 2, "type_sf": "any"})
    res = []
    for loc in d.get("locations", []):
        if loc.get("type") != "stop":
            continue
        stop_id = (loc.get("properties") or {}).get("stopId", "")
        site = int(stop_id) - 18000000 if stop_id.isdigit() and int(stop_id) > 18000000 else 0
        name = loc.get("name", "")
        locality = (loc.get("properties") or {}).get("mainLocality", "")
        short = name[len(locality) + 2:] if locality and name.startswith(locality + ", ") else name
        # only a stop with a site number has departures ("id"); any stop can be a trip's end ("tripId")
        res.append({"name": short, "locality": locality, "id": str(site) if site else "", "tripId": loc.get("id", ""),
                    "modes": sorted({PRODUCT.get(c, "") for c in loc.get("productClasses", [])} - {""})})
        if len(res) >= 8:
            break
    return res


def trip(origin, dest, when=None, mode="dep"):
    # (a place: EFA's coordinate form, longitude first)
    params = {"type_origin": "any", "name_origin": origin, "calc_number_of_trips": 3,
              "type_destination": "coord" if isinstance(dest, dict) else "any",
              "name_destination": f"{dest['lon']:.6f}:{dest['lat']:.6f}:WGS84[dd.ddddd]" if isinstance(dest, dict) else dest}
    target = None
    if when:
        t = when_in(when, STOCKHOLM.key)              # (the planner reads Stockholm time)
        target = t.timestamp() * 1000
        params.update({"itd_date": t.strftime("%Y%m%d"), "itd_time": t.strftime("%H%M"),
                       "itd_trip_date_time_dep_arr": "arr" if mode == "arr" else "dep"})
    d = get(f"{PLANNER}/trips", params)
    found = []
    for j in d.get("journeys", []):
        legs = []
        for L in j.get("legs", []):
            t = L.get("transportation") or {}
            cls = (t.get("product") or {}).get("class")
            o, e = L.get("origin", {}), L.get("destination", {})
            legs.append({
                "walk": cls in WALK_CLASSES or not t,
                "line": t.get("disassembledName") or t.get("number") or "",
                "mode": PRODUCT.get(cls, ""),
                "look": look(PRODUCT.get(cls, ""), t.get("disassembledName") or t.get("number") or ""),
                "from": (o.get("parent") or {}).get("disassembledName") or o.get("disassembledName") or o.get("name", ""),
                "to": (e.get("parent") or {}).get("disassembledName") or e.get("disassembledName") or e.get("name", ""),
                "dep": ms_utc(o.get("departureTimeEstimated") or o.get("departureTimePlanned")),
                "arr": ms_utc(e.get("arrivalTimeEstimated") or e.get("arrivalTimePlanned")),
                "delay": round((ms_utc(o.get("departureTimeEstimated")) - ms_utc(o.get("departureTimePlanned"))) / 60000)
                         if o.get("departureTimeEstimated") and o.get("departureTimePlanned") else 0,
                "shape": thin(L.get("coords")),
            })
        found.append(legs)
    # strict: the planner also gives trips arriving after an "arrive by" time, or just before a "leave at"
    return journeys(found, target, mode, strict=True)
