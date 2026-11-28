"""What addevent.py, editevent.py and delevent.py share: where the synced calendars are, finding an
event's file, syncing a calendar with Google, the local time zone, the JSON answer."""
import glob
import json
import os
import subprocess
import sys
import zoneinfo

ROOT = os.path.expanduser("~/.local/share/calendars")
PAIR = "google"          # the pair name in ~/.config/vdirsyncer/config


def out(**o):
    """the answer for the calendar pill, and done"""
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def event_files(uid):
    """The .ics files holding this UID: <uid>.ics (written by addevent.py), else those whose UID
    line says it (Google's files aren't named after it; long lines are folded: unfold first)."""
    named = glob.glob(os.path.join(ROOT, "*", glob.escape(uid) + ".ics"))
    if named:
        return named
    want = b"\nUID:" + uid.encode()
    found = []
    for p in glob.glob(os.path.join(ROOT, "*", "*.ics")):
        try:
            with open(p, "rb") as f:
                data = f.read()
        except OSError:
            continue
        flat = b"\n" + data.replace(b"\r\n", b"\n").replace(b"\n ", b"").replace(b"\n\t", b"")
        i = flat.find(want)
        if i >= 0 and flat[i + len(want):i + len(want) + 1] in (b"\n", b""):
            found.append(p)
    return found


def sync(collections):
    """sync these calendars (folder names) with Google now, blocking (OSTROBAR_NO_SYNC: not)"""
    if os.environ.get("OSTROBAR_NO_SYNC"):
        return
    for col in collections:
        subprocess.run(["vdirsyncer", "sync", f"{PAIR}/{col}"], timeout=120,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def collection(path):
    """the calendar (folder name) an event's file is in"""
    return os.path.basename(os.path.dirname(path))


def local_zone():
    try:
        return zoneinfo.ZoneInfo(os.path.realpath("/etc/localtime").split("zoneinfo/")[-1])
    except Exception:
        return zoneinfo.ZoneInfo("Europe/Stockholm")
