"""An app with notifications: noteapp.py FILE. Each line added to FILE is one to show ({"title": …, "hints": …}), or {"close": N}.
Prints what it's told of them. With --server it's another program that gets the notifications."""
import json, sys, time
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME, PATH = "org.freedesktop.Notifications", "/org/freedesktop/Notifications"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
if sys.argv[1] == "--server":
    name = dbus.service.BusName(NAME, bus, replace_existing=False, do_not_queue=True)
    GLib.MainLoop().run()


def said(what):
    return lambda n, about: print(what, n, about, flush=True)


for signal, what in (("ActionInvoked", "action"), ("NotificationClosed", "closed"), ("NotificationReplied", "replied")):
    bus.add_signal_receiver(said(what), signal, NAME, path=PATH)
server = dbus.Interface(bus.get_object(NAME, PATH, follow_name_owner_changes=True), NAME)
lines = open(sys.argv[1])


def picture(size):
    pixels = b"".join(bytes([255, 200 * x // size, 0]) for y in range(size) for x in range(size))
    return dbus.Struct((size, size, size * 3, False, 8, 3, dbus.ByteArray(pixels)), signature="iiibiiay")


def send():
    for line in lines:
        # The bar may still be starting.
        while not bus.name_has_owner(NAME):
            time.sleep(0.05)
        one = json.loads(line)
        if "close" in one:
            server.CloseNotification(dbus.UInt32(one["close"]))
            continue
        hints = dict(one.get("hints", {}))
        if "urgency" in hints:
            hints["urgency"] = dbus.Byte(hints["urgency"])
        if one.get("picture"):
            hints["image-data"] = picture(64)
        n = server.Notify(one.get("app", "App"), dbus.UInt32(one.get("replaces", 0)), one.get("icon", ""), one["title"], one.get("body", ""),
                          dbus.Array(one.get("actions", []), signature="s"), dbus.Dictionary(hints, signature="sv"), -1)
        print("sent", int(n), flush=True)
    return True


GLib.timeout_add(50, send)
GLib.MainLoop().run()
