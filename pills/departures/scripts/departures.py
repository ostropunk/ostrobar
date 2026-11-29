#!/usr/bin/env python3
"""Departure-board data for ostrobar, from one of several providers (scripts/providers/<name>.py).
Standard library only, never crashes: every command prints exactly one JSON object,
{"ok": false, "error": "..."} on failure.

  departures.py <provider> info                       its name, credits and refresh (no network)
  departures.py <provider> departures --stop ID       departures from a stop (every direction)
  departures.py <provider> search --query "slussen"   find stops (to change stop, or a trip's destination)
  departures.py <provider> trip --from TRIPID --to TRIPID [--when YYYYMMDDHHMM --mode dep|arr]
                                                      the next journeys (default: leaving now)

A stop has two ids: "id" for its departures and "tripId" for trips (the same for most providers).
Every answer carries the provider's "credits" (the texts and links the card shows, as its terms ask)
and "refresh" (how often the board may ask, in seconds).

A provider is a module with:
  INFO = {"name": …, "credits": [{"text", "url"}], "refresh": {"open", "near", "far"},
          "identify": True if its terms want the app and a contact named in every request}
  departures(stop) → {"stopName", "departures": [...], "directions": [...], "stopDeviations": [...]}
  search(query)    → [{"name", "locality", "id", "tripId", "modes"}]
  trip(origin, dest, when, mode) → {"journeys": [...], "mode", "target"}
in the shape providers/sl.py gives (the first one). get() below is for their HTTP requests,
journeys() makes trip()'s answer from the journeys they found.
"""
import argparse
import datetime as dt
import importlib.util
import json
import os
import pathlib
import sys
import urllib.parse
import urllib.request

PROVIDERS = ("entur", "sl", "swiss", "transitous")
HERE = pathlib.Path(__file__).resolve().parent


def _identity():
    """elements/scripts/identity.py, loaded by its file (this runs with python -I: no import path)."""
    import importlib.util
    f = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts" / "identity.py"
    spec = importlib.util.spec_from_file_location("identity", f)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod
TIMEOUT = 12
VERSION = "0.1"
# who's asking: the name and page the "identify" providers' terms want in every request
# (elements/identity.json; a fork names itself there). Without a page those providers stay off.
APP, CONTACT = _identity().identity()
USER_AGENT = _identity().user_agent("departures", VERSION)


def out(**o):
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def get(url, params=None, headers=None):
    """GET url (with query params) → the JSON answer."""
    if params:
        url += "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, **(headers or {})})
    with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
        return json.loads(r.read().decode("utf-8"))


def journeys(found, target=None, mode="dep", strict=False):
    """A provider's trip() answer from the journeys it found, each its legs (or (legs, changes) when
    the provider counts the changes itself). Leaves out a journey that's already gone; strict (a
    planner that answers around the time asked): also one arriving after an "arrive by" time, or
    leaving well before a "leave at" one. Arrive by: the latest that makes it is the one to take."""
    now = dt.datetime.now().timestamp() * 1000
    keep = []
    for f in found:
        legs, changes = f if isinstance(f, tuple) else (f, None)
        if not legs:
            continue
        ride = [x for x in legs if not x["walk"]]
        dep = (ride[0] if ride else legs[0])["dep"]
        if dep < now - 30000:          # the planners also return the trip that just left
            continue
        if strict and target and mode == "arr" and legs[-1]["arr"] > target:
            continue
        if strict and target and mode != "arr" and dep < target - 60000:
            continue
        keep.append({"dep": dep, "arr": legs[-1]["arr"], "changes": max(0, len(ride) - 1) if changes is None else changes,
                     "duration": round((legs[-1]["arr"] - legs[0]["dep"]) / 60000), "legs": legs})
    keep.sort(key=lambda j: j["dep"])
    if target and mode == "arr" and keep:
        keep[-1]["best"] = True
    return {"journeys": keep, "mode": mode if target else "now", "target": int(target) if target else 0}


def load(name):
    """The provider's module, by its file (the script runs with python -I: no import path)."""
    spec = importlib.util.spec_from_file_location(f"provider_{name}", HERE / "providers" / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    mod.get = get
    mod.journeys = journeys
    mod.USER_AGENT = USER_AGENT
    mod.APP = APP
    spec.loader.exec_module(mod)
    return mod


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("provider", choices=PROVIDERS)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info")
    p = sub.add_parser("departures"); p.add_argument("--stop", required=True)
    p = sub.add_parser("search"); p.add_argument("--query", required=True)
    p = sub.add_parser("trip"); p.add_argument("--from", dest="origin", required=True); p.add_argument("--to", required=True)
    p.add_argument("--when"); p.add_argument("--mode", choices=["dep", "arr"], default="dep")
    a = ap.parse_args()
    try:
        prov = load(a.provider)
        info = {"provider": a.provider, "providerName": prov.INFO["name"], "credits": prov.INFO["credits"],
                "refresh": prov.INFO.get("refresh", {})}
        if prov.INFO.get("identify") and not CONTACT:
            out(ok=False, **info, needsContact=True,
                error=f"{prov.INFO['name']} asks every app to name itself and a contact; elements/identity.json has no page")
        if a.cmd == "info":
            out(ok=True, **info)
        if a.cmd == "departures":
            out(ok=True, stop=a.stop, fetched=int(dt.datetime.now().timestamp() * 1000), **info,
                **prov.departures(a.stop))
        elif a.cmd == "search":
            out(ok=True, **info, results=prov.search(a.query)[:8])
        else:
            out(ok=True, **info, **prov.trip(a.origin, a.to, a.when, a.mode))
    except SystemExit:
        raise
    except Exception as e:   # network down, a provider's hiccup, odd data: report, don't crash
        out(ok=False, error=f"{type(e).__name__}: {e}"[:200])


if __name__ == "__main__":
    main()
