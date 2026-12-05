"""Switzerland: departures, stops and trips (realtime) from transport.opendata.ch, which serves
opentransportdata.swiss's timetables. No key, no identification needed.

Its terms (https://transport.opendata.ch/docs.html): no fixed limit, but it's shared by thousands of
apps, so cache and don't ask the same thing every few seconds (realtime changes every 30 s:
REFRESH stays at 30 s or more); name the data's source: "Timetable data: opentransportdata.swiss".
A stop's "id" and "tripId" are both its station id. Loaded by ../departures.py, which gives it get() and journeys().
"""
import datetime as dt
import zlib

API = "https://transport.opendata.ch/v1"
INFO = {
    "name": "transport.opendata.ch",
    "credits": [{"text": "Timetable data: opentransportdata.swiss", "url": "https://opentransportdata.swiss/"}],
    "refresh": {"open": 30, "near": 60, "far": 180},
}

# categories → the board's modes (as SL's: METRO, TRAIN, TRAM, BUS, SHIP)
TRAIN = {"S", "SN", "R", "RE", "IR", "IC", "ICE", "EC", "EN", "NJ", "TGV", "RJ", "RJX", "PE", "IRE", "D", "EXT", "TER"}
MODES = {"T": "TRAM", "TRAM": "TRAM", "B": "BUS", "BUS": "BUS", "NFB": "BUS", "NFO": "BUS", "BN": "BUS",
         "EV": "BUS", "M": "METRO", "BAT": "SHIP", "BAV": "SHIP", "FAE": "SHIP", "FUN": "TRAM", "CC": "TRAM"}


def mode(cat):
    cat = (cat or "").upper()
    return "TRAIN" if cat in TRAIN else MODES.get(cat, "")


def ms(s):
    """'2026-11-22T00:16:00+0100' → epoch ms."""
    return int(dt.datetime.strptime(s, "%Y-%m-%dT%H:%M:%S%z").timestamp() * 1000) if s else 0


def line(cat, number):
    """Trains go by category and line ("S 12", "IR 13"); trams and buses by their number. A number
    of five digits or more is the train's own number, not a line ("S 019093" → "S")."""
    cat, number = cat or "", number or ""
    if number.isdigit() and len(number) >= 5:
        number = ""
    return f"{cat} {number}".strip() if mode(cat) in ("TRAIN", "") else number or cat


def departures(stop):
    d = get(f"{API}/stationboard", {"id": stop, "limit": 30})
    deps, dirs = [], {}
    for x in d.get("stationboard", []):
        s = x.get("stop") or {}
        sched = ms(s.get("departure"))
        prog = (s.get("prognosis") or {}).get("departure")
        exp = ms(prog) if prog else sched
        to = x.get("to") or ""
        code = 10 + zlib.crc32(to.encode()) % 1000000     # no direction ids: one from the destination
        dirs.setdefault(code, to)
        deps.append({
            "line": line(x.get("category"), x.get("number")),
            "mode": mode(x.get("category")),
            "group": x.get("operator") or "",
            "destination": to,
            "direction": code,
            "directionName": to,
            "scheduled": sched,
            "expected": exp,
            "delay": s.get("delay") or 0,
            "cancelled": False,
            "state": "EXPECTED" if prog else "SCHEDULED",
            "platform": (s.get("prognosis") or {}).get("platform") or s.get("platform") or "",
            "deviations": [],
        })
    deps.sort(key=lambda z: z["expected"])
    return {"stopName": (d.get("station") or {}).get("name", ""), "departures": deps,
            "directions": [{"code": k, "name": v} for k, v in sorted(dirs.items())], "stopDeviations": []}


def search(query):
    res = []
    for s in get(f"{API}/locations", {"query": query, "type": "station"}).get("stations", []):
        if not s.get("id"):
            continue
        name = s.get("name", "")
        # "Zürich, Zoo": the place, then the stop
        place, _, short = name.partition(", ")
        res.append({"name": short or name, "locality": place if short else "", "id": str(s["id"]),
                    "tripId": str(s["id"]), "modes": [m for m in [mode({"train": "IR", "tram": "T", "bus": "B",
                                                                         "ship": "BAT"}.get(s.get("icon"), ""))] if m]})
        if len(res) >= 8:
            break
    return res


def trip(origin, dest, when=None, mode_="dep"):
    if isinstance(dest, dict):   # (no coordinates in connections: the station nearest the place)
        near = [s for s in get(f"{API}/locations", {"x": dest["lat"], "y": dest["lon"], "type": "station"}).get("stations", [])
                if s.get("id")]
        if not near:
            return journeys([], None, mode_)
        dest = str(near[0]["id"])
    params = {"from": origin, "to": dest, "limit": 3}
    target = None
    if when:
        t = when_in(when, "Europe/Zurich")            # (the API reads Swiss time)
        target = t.timestamp() * 1000
        params.update({"date": t.strftime("%Y-%m-%d"), "time": t.strftime("%H:%M"),
                       "isArrivalTime": 1 if mode_ == "arr" else 0})
    d = get(f"{API}/connections", params)
    found = []
    for c in d.get("connections", []):
        legs = []
        for s in c.get("sections", []):
            j = s.get("journey")
            dep, arr = s.get("departure") or {}, s.get("arrival") or {}
            planned = ms(dep.get("departure"))
            prog = (dep.get("prognosis") or {}).get("departure")
            start = ms(prog) if prog else planned
            legs.append({
                "walk": j is None,
                "line": line(j.get("category"), j.get("number")) if j else "",
                "mode": mode(j.get("category")) if j else "",
                "from": (dep.get("station") or {}).get("name", ""),
                "to": (arr.get("station") or {}).get("name", ""),
                "dep": start,
                "arr": ms(((arr.get("prognosis") or {}).get("arrival")) or arr.get("arrival")),
                "delay": round((start - planned) / 60000) if prog and planned else 0,
                "shape": thin([[c.get("x"), c.get("y")] for c in
                               ([(p.get("station") or {}).get("coordinate") or {} for p in (j or {}).get("passList", [])]
                                or [(dep.get("station") or {}).get("coordinate") or {}, (arr.get("station") or {}).get("coordinate") or {}])
                               if c.get("x") is not None and c.get("y") is not None]),
            })
        found.append((legs, c["transfers"]) if c.get("transfers") is not None else legs)
    return journeys(found, target, mode_)
