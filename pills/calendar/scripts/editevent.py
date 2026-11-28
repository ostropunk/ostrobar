#!/usr/bin/env python3
"""Change an event in a synced calendar, in place (its UID, alarms, guests and the rest stay),
then push it to Google.

Finds the event's .ics in the calendar folders (~/.local/share/calendars/<id>/) by its UID (a
Google event's file isn't named after it), changes what's given, raises SEQUENCE, writes it back
and syncs it to Google.

Google changes an event a little right after it's uploaded, and vdirsyncer's conflict resolution
lets Google's side win: an edit made before that change came back would be thrown away. So (as
delevent.py): sync the calendar first, then edit, then sync again (blocking).

usage: editevent.py --uid 1234@google.com --title "Dentist" --date 2026-11-18
                    [--start 14:00 --end 15:00]  (omit for an all-day event)
                    [--location "Main street 1"]  ("" clears it)
Prints {"ok": true, "uid": "..."} or {"ok": false, "error": "..."}.

Not for repeating events (the change would hit every one) or ones over several days (the form
has one date): those are refused.
"""
import argparse
import datetime as dt
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))     # (python3 -I leaves this folder out)
from calendars import collection, event_files, local_zone, out, sync  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--uid", required=True)
    ap.add_argument("--title", required=True)
    ap.add_argument("--date", required=True)
    ap.add_argument("--start")
    ap.add_argument("--end")
    ap.add_argument("--location")
    a = ap.parse_args()

    try:
        import icalendar
    except ImportError:
        out(ok=False, error="python-icalendar is not installed")

    title = a.title.strip()
    if not title:
        out(ok=False, error="the event needs a title")
    path = next(iter(event_files(a.uid)), None)
    if path is None:
        out(ok=False, error="the event wasn't found (synced away?)")
    if "@virtual" in path:
        out(ok=False, error="this calendar is read-only")
    sync([collection(path)])                                 # Google's latest version first (see above)
    path = next(iter(event_files(a.uid)), None)
    if path is None:
        out(ok=False, error="the event was deleted elsewhere")

    with open(path, "rb") as f:
        cal = icalendar.Calendar.from_ical(f.read())
    evs = [c for c in cal.walk("VEVENT") if str(c.get("uid")) == a.uid]
    if len(evs) != 1 or evs[0].get("recurrence-id") is not None:
        out(ok=False, error="a repeating event: change it in your calendar app")
    ev = evs[0]
    if ev.get("rrule") is not None:
        out(ok=False, error="a repeating event: change it in your calendar app")

    def put(name, value):
        if name in ev:
            del ev[name]
        if value is not None and value != "":
            ev.add(name, value)

    day = dt.date.fromisoformat(a.date)
    put("summary", title)
    if a.location is not None:
        put("location", a.location.strip())
    if a.start:
        tz = local_zone()
        sh, sm = map(int, a.start.split(":"))
        eh, em = map(int, (a.end or a.start).split(":"))
        start = dt.datetime(day.year, day.month, day.day, sh, sm, tzinfo=tz)
        end = dt.datetime(day.year, day.month, day.day, eh, em, tzinfo=tz)
        if end <= start:                       # e.g. 23:00–01:00 → ends the next day
            end += dt.timedelta(days=1)
        put("dtstart", start)
        put("dtend", end)
    else:
        put("dtstart", day)                    # all day; DTEND is exclusive
        put("dtend", day + dt.timedelta(days=1))
    if "duration" in ev:
        del ev["duration"]
    now = dt.datetime.now(dt.timezone.utc)
    put("dtstamp", now)
    put("last-modified", now)
    put("sequence", int(ev.get("sequence", 0)) + 1)
    cal.add_missing_timezones()

    tmp = path + ".tmp"
    with open(tmp, "wb") as f:
        f.write(cal.to_ical())
    os.replace(tmp, path)

    sync([collection(path)])                                 # and the change up to Google now
    out(ok=True, uid=a.uid)


if __name__ == "__main__":
    main()
