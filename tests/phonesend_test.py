#!/usr/bin/env python3
"""pills/phone/scripts/phone.py reply / send against a stand-in KDE Connect, on a bus of its own (dbus-run-session:
the real one and the phone are never asked): it's done once the phone tells of the message sent (not of another
conversation's, nor of one received), and an error from KDE Connect is told.
    python3 tests/phonesend_test.py      (exit 1 on a failure)
"""
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "pills/phone/scripts/phone.py"
try:
    from jeepney import DBusAddress, MessageType, new_error, new_method_return, new_signal
    from jeepney.bus_messages import message_bus
    from jeepney.io.blocking import open_dbus_connection
except ImportError:
    print("skip: no python-jeepney")
    sys.exit(0)
if "--inside" not in sys.argv:
    if not shutil.which("dbus-run-session"):
        print("skip: no dbus-run-session")
        sys.exit(0)
    sys.exit(subprocess.run(["dbus-run-session", "--", sys.executable, __file__, "--inside"],
                            env={k: v for k, v in os.environ.items() if k != "DBUS_SESSION_BUS_ADDRESS"}, timeout=60).returncode)

IFACE = "org.kde.kdeconnect.device.conversations"
TYPES = "(isa(s)xiixixa(xsss))"
said = []           # what was asked of it: (method, body)


def sms(thread, number, kind):
    return ("v", ((TYPES, (1, "hi", [(number,)], 1000, kind, 1, thread, 7, 0, [])),))


def stand_in(conn):
    while True:
        m = conn.receive()
        if m.header.message_type != MessageType.method_call:
            continue
        what = m.header.fields.get(3)
        said.append((what, m.body))
        at = DBusAddress(m.header.fields.get(1), interface=IFACE)
        if m.body[0] == 13:
            conn.send(new_error(m, "org.test.No", "s", ("no such conversation",)))
            continue
        conn.send(new_method_return(m))
        # another conversation's, one received, and only then the one sent
        for wait, (types, body) in ((0.2, sms(99, "0709999999", 2)), (0.2, sms(5, "0701234567", 1)), (0.4, sms(5, "+46701234567", 2))):
            time.sleep(wait)
            conn.send(new_signal(at, "conversationUpdated", types, body))


server = open_dbus_connection(bus="SESSION")
server.send_and_get_reply(message_bus.RequestName("org.kde.kdeconnect"))
threading.Thread(target=stand_in, args=(server,), daemon=True).start()
bad = 0


def check(what, ok, got=""):
    global bad
    bad += not ok
    print(("ok   " if ok else "FAIL ") + what + ("" if ok else f": {got}"))


def run(*args, text="hello"):
    t = time.time()
    r = subprocess.run([sys.executable, "-I", str(SCRIPT), *args], input=text, capture_output=True, text=True, timeout=20)
    try:
        return json.loads(r.stdout), time.time() - t
    except ValueError:
        return {"out": r.stdout, "err": r.stderr[-500:]}, time.time() - t


for what, args in (("an answer", ("reply", "dev1", "5")), ("a new message", ("send", "dev1", "070-123 45 67"))):
    d, took = run(*args)
    check(f"{what}: done once the phone tells of it", d == {"ok": True, "seen": True} and 0.75 < took < 5, (d, round(took, 2)))
    check("… its text as typed", "hello" in said[-1][1], said[-1:])
d, _ = run("reply", "dev1", "13")
check("an error is told", d == {"ok": False, "error": "no such conversation"}, d)
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
