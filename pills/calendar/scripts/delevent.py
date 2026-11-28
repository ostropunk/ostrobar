#!/usr/bin/env python3
"""Delete an event (by UID) from the synced calendars and from Google: one written by addevent.py
(<uid>.ics) or any other (the file whose UID line says it; Google's files aren't named after it).
    usage: delevent.py --uid 1234-…
Prints {"ok": true} or {"ok": false, "error": "..."}.  A missing event counts as deleted.

Google edits an event slightly right after it's uploaded. vdirsyncer lets an edit win over a
delete, so deleting locally before that edit has been synced back gets undone (the event is
restored). So: sync the calendar first, then delete, then sync again (all blocking).
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))     # (python3 -I leaves this folder out)
from calendars import collection, event_files, sync  # noqa: E402


ap = argparse.ArgumentParser()
ap.add_argument("--uid", required=True)
a = ap.parse_args()
if not a.uid or "/" in a.uid or a.uid.startswith("."):
    print(json.dumps({"ok": False, "error": "bad uid"}))
    raise SystemExit

try:
    files = event_files(a.uid)
    if any("@virtual" in p for p in files):
        print(json.dumps({"ok": False, "error": "this calendar is read-only"}))
        raise SystemExit
    cols = {collection(p) for p in files}
    sync(cols)                                    # pick up Google's version of the event first
    for path in event_files(a.uid):               # (found again: the sync may have renamed it)
        os.remove(path)
    sync(cols)                                    # now the deletion goes to Google
    left = event_files(a.uid)
    print(json.dumps({"ok": not left} if not left else {"ok": False, "error": "event came back after sync"}))
except Exception as e:
    print(json.dumps({"ok": False, "error": f"{type(e).__name__}: {e}"[:200]}))
