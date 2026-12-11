"""A stand-in departures provider for the tests: a made-up board, never the network (tests must not
call a real provider's service: their rates are limited, and a test run is many calls).
tests/lib.sh's dummy_departures copies it into the bar's pills/departures/scripts/providers/ as
dummy.py while a test runs, and takes it out again. Loaded by ../departures.py like any provider.
"""
import datetime as dt

INFO = {
    "name": "Test board",
    "credits": [],
    "refresh": {"open": 30, "near": 60, "far": 180},
}

STOP = {"id": "1", "tripId": "1", "name": "Teststopp"}
LINES = [("1", "Norr", 1), ("2", "Söder", 2), ("3", "Väster", 1), ("4", "Öster", 2)]


def departures(stop):
    """A departure every 2 minutes for the next hour, the lines in turn, from the next whole minute."""
    now = dt.datetime.now().replace(second=0, microsecond=0) + dt.timedelta(minutes=1)
    deps = []
    for n in range(30):
        line, dest, code = LINES[n % len(LINES)]
        t = int((now + dt.timedelta(minutes=2 * n)).timestamp() * 1000)
        deps.append({"line": line, "mode": "BUS", "look": "", "group": "", "destination": dest,
                     "direction": code, "directionName": dest, "scheduled": t, "expected": t, "delay": 0,
                     "cancelled": False, "state": "EXPECTED", "platform": "A", "deviations": []})
    return {"stopName": STOP["name"], "departures": deps,
            "directions": [{"code": 1, "name": "Norr"}, {"code": 2, "name": "Söder"}], "stopDeviations": []}


def search(query):
    return [dict(STOP)]


def trip(origin, dest, when, mode):
    return {"journeys": []}
