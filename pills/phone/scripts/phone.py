#!/usr/bin/env python3
"""The phone's SMS for ostrobar's phone pill, through KDE Connect's D-Bus API (kdeconnectd).

    phone.py threads DEVICE                 the conversations, newest first: one line of JSON
    phone.py thread DEVICE ID [COUNT]       the last COUNT (30) messages of one, oldest first
    phone.py reply DEVICE ID [TEXT]         answer in a conversation (TEXT, else stdin: the bar's way)
    phone.py send DEVICE NUMBER [TEXT]      a new message to a number (the same)
    phone.py event DEVICE ICS               an event (iCalendar text) to the phone as a .ics file: its
                                            calendar app offers to add it (the file: the runtime dir)

A message: {"thread", "addresses": [...], "names": [...], "body", "date" (ms), "sent", "read"}.
Names come from the contacts KDE Connect has synced (~/.local/share/kpeoplevcard/kdeconnect-<id>/),
else the number. Everything stays on this computer: nothing is cached or logged here.
"""
import json
import os
import re
import sys
import time
from pathlib import Path

from jeepney import DBusAddress, MatchRule, new_method_call
from jeepney.io.blocking import open_dbus_connection
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "elements" / "scripts"))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)

BUS = "org.kde.kdeconnect"
IFACE = "org.kde.kdeconnect.device.conversations"


def out(o):
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def device_path(dev):
    if not re.fullmatch(r"[A-Za-z0-9_]+", dev):
        out({"ok": False, "error": "bad device id"})
    return f"/modules/kdeconnect/devices/{dev}"


def digits(n):
    """A number in a comparable form: its last 9 digits (+46 70… and 070… meet)."""
    d = re.sub(r"\D", "", n or "")
    return d[-9:] if len(d) >= 7 else d


def contacts(dev):
    names = {}
    folder = paths.home("data") / "kpeoplevcard" / f"kdeconnect-{dev}"
    for f in folder.glob("*.vcf") if folder.is_dir() else []:
        try:
            text = f.read_text(errors="replace")
        except OSError:
            continue
        fn = re.search(r"^FN[^:]*:(.+)$", text, re.M)
        for tel in re.findall(r"^TEL[^:]*:(.+)$", text, re.M):
            if fn:
                names[digits(tel)] = fn.group(1).strip()
    return names


def message(v, names):
    # (event, body, addresses a(s), date, type, read, threadID, uID, subID, attachments a(xsss))
    _, body, addrs, date, kind, read, thread, uid, _, attach = v
    addresses = [a[0] if isinstance(a, tuple) else a for a in addrs]
    return {"thread": thread, "id": uid, "addresses": addresses,
            "names": [names.get(digits(a), a) for a in addresses],
            "body": body, "date": date, "sent": kind == 2, "read": bool(read), "attachments": len(attach)}


def unvariant(v):
    return v[1] if isinstance(v, tuple) and len(v) == 2 and isinstance(v[0], str) else v


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    what, dev = sys.argv[1], sys.argv[2]
    path = device_path(dev)
    addr = DBusAddress(path, bus_name=BUS, interface=IFACE)
    try:
        conn = open_dbus_connection(bus="SESSION")
    except Exception as e:
        out({"ok": False, "error": f"D-Bus: {e}"})
    names = contacts(dev)

    def call(method, sig=None, *args):
        return conn.send_and_get_reply(new_method_call(addr, method, sig, args) if sig else new_method_call(addr, method), timeout=10)

    if what == "threads":
        call("requestAllConversationThreads")
        time.sleep(1.5)                          # the phone answers with the newest of each thread
        reply = call("activeConversations")
        msgs = [message(unvariant(v), names) for v in reply.body[0]]
        msgs.sort(key=lambda m: m["date"], reverse=True)
        for m in msgs:
            m["body"] = m["body"][:160]
        out({"ok": True, "threads": msgs})

    # the conversations' signals from here on
    # (no sender: they carry kdeconnectd's unique name, not org.kde.kdeconnect, so it wouldn't match)
    rule = MatchRule(type="signal", interface=IFACE, path=path)

    def listen():
        conn.send_and_get_reply(new_method_call(
            DBusAddress("/org/freedesktop/DBus", bus_name="org.freedesktop.DBus", interface="org.freedesktop.DBus"),
            "AddMatch", "s", (rule.serialise(),)), timeout=5)

    def send_message(ours, method, types, *args):
        """Send it, then wait until the phone tells of it (a message sent by us that `ours` knows), so
        what's read next has it; 8 s at most (no signal there, an old KDE Connect): sent all the same."""
        listen()
        with conn.filter(rule) as queue:
            try:
                reply = call(method, types, *args)
            except TimeoutError:
                out({"ok": False, "error": "KDE Connect didn't answer"})
            if reply.header.message_type.name == "error":
                out({"ok": False, "error": str(reply.body[0] if reply.body else "D-Bus error")[:200]})
            end = time.time() + 8
            while time.time() < end:
                try:
                    sig = conn.recv_until_filtered(queue, timeout=max(0.1, end - time.time()))
                except TimeoutError:
                    break
                if sig.header.fields.get(3) in ("conversationUpdated", "conversationCreated"):
                    m = message(unvariant(sig.body[0]), names)
                    if m["sent"] and ours(m):
                        out({"ok": True, "seen": True})
        out({"ok": True, "seen": False})

    if what == "thread":
        thread = int(sys.argv[3])
        count = int(sys.argv[4]) if len(sys.argv) > 4 else 30
        listen()
        got = {}
        with conn.filter(rule) as queue:
            call("requestConversation", "xii", thread, 0, count)
            end = time.time() + 6
            while time.time() < end:
                try:
                    sig = conn.recv_until_filtered(queue, timeout=max(0.1, end - time.time()))
                except TimeoutError:
                    break
                name = sig.header.fields.get(3)       # member
                if name in ("conversationUpdated", "conversationCreated"):
                    m = message(unvariant(sig.body[0]), names)
                    if m["thread"] == thread:
                        got[(m["id"], m["date"])] = m
                elif name == "conversationLoaded" and sig.body[0] == thread:
                    end = min(end, time.time() + 0.3)  # a last straggler, then done
        msgs = sorted(got.values(), key=lambda m: m["date"])[-count:]
        out({"ok": True, "thread": thread, "messages": msgs})

    # the message's text on stdin (a command line anyone on the computer can read); as the last
    # argument still works, for a script of your own
    def text():
        return sys.argv[4] if len(sys.argv) > 4 else sys.stdin.read()

    if what == "reply":
        thread = int(sys.argv[3])
        send_message(lambda m: m["thread"] == thread, "replyToConversation", "xsav", thread, text(), [])

    if what == "send":
        number = re.sub(r"[^\d+]", "", sys.argv[3])
        if not number:
            out({"ok": False, "error": "no number"})
        send_message(lambda m: digits(number) in map(digits, m["addresses"]),
                     "sendWithoutConversation", "avsav", [("(s)", (number,))], text(), [])

    if what == "event":
        ics = sys.argv[3]
        if not ics.startswith("BEGIN:VCALENDAR") or len(ics) > 65536:
            out({"ok": False, "error": "not an event"})
        m = re.search(r"^SUMMARY:(.*)$", ics, re.M)
        name = re.sub(r"[^\w\- ]+", "", m.group(1) if m else "")[:40].strip() or "event"
        folder = paths.runtime() / "ostrobar-phone"
        folder.mkdir(mode=0o700, exist_ok=True)
        for old in folder.glob("*.ics"):         # (the phone has had them by now)
            if time.time() - old.stat().st_mtime > 3600:
                old.unlink(missing_ok=True)
        f = folder / f"{name}.ics"
        f.touch(mode=0o600)
        f.write_text(ics, encoding="utf-8")
        share = DBusAddress(path + "/share", bus_name=BUS, interface="org.kde.kdeconnect.device.share")
        try:
            reply = conn.send_and_get_reply(new_method_call(share, "shareUrl", "s", (f.as_uri(),)), timeout=10)
        except Exception as e:
            out({"ok": False, "error": f"{type(e).__name__}: {e}"[:200]})
        if reply.header.message_type.name == "error":
            f.unlink(missing_ok=True)
            out({"ok": False, "error": str(reply.body[0] if reply.body else "D-Bus error")[:200]})
        out({"ok": True, "file": str(f)})

    sys.exit(__doc__)


if __name__ == "__main__":
    main()
