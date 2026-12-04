#!/usr/bin/env python3
"""Add an event to a synced calendar, then push it to Google.

Writes a new .ics into the calendar's vdirsyncer folder (~/.local/share/calendars/<id>/),
which khal sees immediately, then starts vdirsyncer.service so it reaches Google now
instead of at the next 15-minute sync.

usage: addevent.py --calendar "Personal" --title "Dentist" --date 2026-11-18
                   (--calendar "": the first calendar that can be written to)
                   [--start 14:00 --end 15:00]  (omit for an all-day event)
                   [--location "Main street 1"]
                   [--alarm 0]   a notification N minutes before the start (phone/Google reminds you)
                   [--uid ID]    the event's UID (one shared from another pill); else a new one
Prints {"ok": true, "uid": "..."} or {"ok": false, "error": "..."}.
"""
import argparse
import datetime as dt
import glob
import os
import re
import subprocess
import sys
import uuid

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))     # (python3 -I leaves this folder out)
from calendars import ROOT, local_zone, out  # noqa: E402


def calendar_dir(name):
    if not name:                               # "": the first one that can be written to
        for d in sorted(glob.glob(os.path.join(ROOT, "*/"))):
            if "@virtual" not in d and os.path.exists(os.path.join(d, "displayname")):
                return d
        return None
    for d in glob.glob(os.path.join(ROOT, "*/")):
        try:
            with open(os.path.join(d, "displayname"), encoding="utf-8") as f:
                if f.read().strip() == name:
                    return d
        except OSError:
            pass
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calendar", required=True)
    ap.add_argument("--title", required=True)
    ap.add_argument("--date", required=True)
    ap.add_argument("--start")
    ap.add_argument("--end")
    ap.add_argument("--location", default="")
    ap.add_argument("--alarm", type=int, default=None)
    ap.add_argument("--uid", default="")
    a = ap.parse_args()
    if a.uid and (not re.fullmatch(r"[\w.@+=-]{1,200}", a.uid, re.ASCII) or a.uid.startswith(".")):
        out(ok=False, error="bad uid")

    try:
        import icalendar
    except ImportError:
        out(ok=False, error="python-icalendar is not installed")

    title = a.title.strip()
    if not title:
        out(ok=False, error="the event needs a title")
    d = calendar_dir(a.calendar)
    if d is None:
        out(ok=False, error=f"calendar '{a.calendar}' not found")
    if "@virtual" in d:
        out(ok=False, error=f"'{a.calendar}' is read-only")

    day = dt.date.fromisoformat(a.date)
    ev = icalendar.Event()
    uid = a.uid or str(uuid.uuid4())
    ev.add("uid", uid)
    ev.add("summary", title)
    ev.add("dtstamp", dt.datetime.now(dt.timezone.utc))
    if a.location.strip():
        ev.add("location", a.location.strip())
    if a.start:
        tz = local_zone()
        sh, sm = map(int, a.start.split(":"))
        eh, em = map(int, (a.end or a.start).split(":"))
        start = dt.datetime(day.year, day.month, day.day, sh, sm, tzinfo=tz)
        end = dt.datetime(day.year, day.month, day.day, eh, em, tzinfo=tz)
        if end <= start:                       # e.g. 23:00–01:00 → ends the next day
            end += dt.timedelta(days=1)
        ev.add("dtstart", start)
        ev.add("dtend", end)
    else:
        ev.add("dtstart", day)                 # all day; DTEND is exclusive
        ev.add("dtend", day + dt.timedelta(days=1))

    if a.alarm is not None:
        al = icalendar.Alarm()
        al.add("action", "DISPLAY")
        al.add("description", title)
        al.add("trigger", dt.timedelta(minutes=-max(0, a.alarm)))
        ev.add_component(al)

    cal = icalendar.Calendar()
    cal.add("prodid", "-//ostrobar//calendar//EN")
    cal.add("version", "2.0")
    cal.add_component(ev)
    cal.add_missing_timezones()

    path = os.path.join(d, uid + ".ics")
    tmp = path + ".tmp"
    with open(tmp, "wb") as f:
        f.write(cal.to_ical())
    os.replace(tmp, path)

    # upload now (systemd serialises it with the timer's runs); OSTROBAR_NO_SYNC=1 for testing
    if not os.environ.get("OSTROBAR_NO_SYNC"):
        subprocess.run(["systemctl", "--user", "start", "--no-block", "vdirsyncer.service"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    out(ok=True, uid=uid)


if __name__ == "__main__":
    main()
