#!/usr/bin/env python3
"""Agenda data for ostrobar's calendar, read from khal.

Calendars are synced from Google by vdirsyncer (~/.config/vdirsyncer/config,
every 15 min via vdirsyncer.timer) into ~/.local/share/calendars, and khal
(~/.config/khal/config) reads them. khal does the recurrence expansion and keeps
its own index, so this stays fast even with thousands of events.

Prints JSON:
  {"status": "ok" | "nokhal" | "error",
   "events": [{"cal", "color", "holiday", "title", "location", "allDay",
               "startDate", "endDate", "startTime", "endTime",
               "uid", "description", "repeats"}],
   "byDay":  {"YYYY-MM-DD": [event index, ...]},   # all-day first, then by time
   "errors": []}

Usage: agenda.py --from 2026-10-26 --to 2026-12-06      (both inclusive)
"""
import argparse
import datetime as dt
import glob
import os
import json
import shutil
import subprocess
import sys

FIELDS = ["uid", "title", "location", "calendar", "calendar-color", "start-date",
          "end-date", "start-time", "end-time", "all-day", "status", "description", "repeat-symbol"]
FALLBACK_COLOR = "#A7C080"


def emit(**obj):
    obj.setdefault("events", [])
    obj.setdefault("byDay", {})
    obj.setdefault("errors", [])
    obj.setdefault("calendars", [])
    print(json.dumps(obj, ensure_ascii=False))
    sys.exit(0)


def rgb(color):
    """Google/khal colours are #RRGGBBAA; Qt would read 8 digits as #AARRGGBB."""
    c = (color or "").strip()
    if c.startswith("#") and len(c) == 9:
        return c[:7]
    return c if c.startswith("#") and len(c) == 7 else FALLBACK_COLOR


def all_calendars():
    """Every synced calendar (name + colour), so colour mapping is stable even for
    calendars with no events in the visible range. Same folders khal reads."""
    cals = []
    for d in sorted(glob.glob(os.path.expanduser("~/.local/share/calendars/*/"))):
        def meta(name):
            try:
                with open(os.path.join(d, name), encoding="utf-8") as f:
                    return f.read().strip()
            except OSError:
                return ""
        cals.append({"name": meta("displayname") or os.path.basename(d.rstrip("/")),
                     "color": rgb(meta("color")),
                     # Google's generated calendars (holidays, …) can't be written to
                     "readOnly": "@virtual" in d})
    return cals


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from", dest="start", required=True)
    ap.add_argument("--to", dest="end", required=True)
    a = ap.parse_args()
    start = dt.date.fromisoformat(a.start)
    end = dt.date.fromisoformat(a.end)

    if not shutil.which("khal"):
        emit(status="nokhal")

    cmd = ["khal", "list", "--day-format", ""]
    for f in FIELDS:
        cmd += ["--json", f]
    # khal's end date is exclusive
    cmd += [start.isoformat(), (end + dt.timedelta(days=1)).isoformat()]
    try:
        out = subprocess.run(cmd, capture_output=True, text=True, timeout=30, check=True).stdout
    except Exception as e:
        emit(status="error", errors=[type(e).__name__])

    events, seen = [], set()
    for line in out.splitlines():           # khal prints one JSON list per day
        line = line.strip()
        if not line.startswith("["):
            continue
        for e in json.loads(line):
            if e.get("status", "").upper() == "CANCELLED":
                continue
            k = (e["uid"], e["start-date"], e["start-time"])
            if k in seen:                   # multi-day events are listed on every day
                continue
            seen.add(k)
            all_day = e["all-day"] == "True"
            cal = e["calendar"]
            desc = e.get("description", "").strip().lower()
            events.append({
                "cal": cal, "color": rgb(e["calendar-color"]),
                # red day: Google's holiday calendars mark official public holidays
                # "Allmän helgdag" / "Public holiday" (observances like Fars dag don't count)
                "holiday": desc.startswith("allmän helgdag") or desc.startswith("public holiday"),
                "title": e["title"].strip(),             # "" for none: the pill says so in its language
                "location": e["location"].strip(),
                "allDay": all_day,
                "startDate": e["start-date"], "endDate": e["end-date"],   # inclusive
                "startTime": "" if all_day else e["start-time"],
                "endTime": "" if all_day else e["end-time"],
                # for the event's own view (and editing it: editevent.py finds it by its uid)
                "uid": e["uid"],
                "description": e.get("description", "").strip(),
                "repeats": bool(e.get("repeat-symbol", "").strip()),
            })

    events.sort(key=lambda x: (x["startDate"], 0 if x["allDay"] else 1, x["startTime"]))
    by_day = {}
    for i, ev in enumerate(events):
        d = max(dt.date.fromisoformat(ev["startDate"]), start)
        last = min(dt.date.fromisoformat(ev["endDate"]), end)
        while d <= last:
            by_day.setdefault(d.isoformat(), []).append(i)
            d += dt.timedelta(days=1)
    # within a day: all-day first, then by start time (multi-day timed events count from 00:00)
    for k, idx in by_day.items():
        idx.sort(key=lambda i: (0 if events[i]["allDay"] else 1,
                                events[i]["startTime"] if events[i]["startDate"] == k else "00:00"))

    emit(status="ok", events=events, byDay=by_day, calendars=all_calendars())


if __name__ == "__main__":
    main()
