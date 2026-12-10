#!/usr/bin/env python3
"""A new or changed calendar event is written in this computer's zone (pills/calendar/scripts/
calendars.py local_zone()): $TZ when it names one, else /etc/localtime's link, else /etc/timezone,
and UTC when nothing names one, never another country's zone (it fell back to Stockholm, so an
event made in Lisbon landed an hour off).
    python3 tests/calendarzone_test.py      (exit 1 on a failure)
"""
import builtins
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "pills" / "calendar" / "scripts"))
import calendars  # noqa: E402

bad = 0


def check(what, got, want):
    global bad
    ok = str(got) == want
    print(("ok   " if ok else "FAIL ") + what + ("" if ok else f": {got}, not {want}"))
    bad += not ok


def zone(tz=None, link="/usr/share/zoneinfo/Europe/Lisbon", timezone_file=None):
    """local_zone() with $TZ, /etc/localtime's target and /etc/timezone's text as given (None: not there)."""
    real_realpath, real_open, env = os.path.realpath, builtins.open, dict(os.environ)

    def realpath(p, *a, **k):
        return (link or "/etc/localtime") if p == "/etc/localtime" else real_realpath(p, *a, **k)

    def fake_open(p, *a, **k):
        if p == "/etc/timezone":
            if timezone_file is None:
                raise FileNotFoundError(p)
            from io import StringIO
            return StringIO(timezone_file)
        return real_open(p, *a, **k)

    os.environ.pop("TZ", None)
    if tz is not None:
        os.environ["TZ"] = tz
    os.path.realpath, builtins.open = realpath, fake_open
    try:
        return calendars.local_zone()
    finally:
        os.path.realpath, builtins.open = real_realpath, real_open
        os.environ.clear(); os.environ.update(env)


check("$TZ names a zone", zone(tz="America/New_York"), "America/New_York")
check("$TZ as a file under zoneinfo", zone(tz=":/usr/share/zoneinfo/Asia/Tokyo"), "Asia/Tokyo")
check("no $TZ: /etc/localtime's link", zone(), "Europe/Lisbon")
check("a $TZ that names nothing: /etc/localtime's link", zone(tz="Nowhere/Land"), "Europe/Lisbon")
check("no link: /etc/timezone", zone(link=None, timezone_file="Europe/Helsinki\n"), "Europe/Helsinki")
check("nothing names one: UTC, not another country's zone", zone(link=None), "UTC")

print("\n" + ("all passed" if not bad else f"{bad} failed"))
sys.exit(1 if bad else 0)
