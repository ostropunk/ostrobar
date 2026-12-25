"""An app with notifications: notification_app.py FILE. Each line added to FILE is one to show ({"title": …, "hints": …}), or {"close": N}.
Prints what it's told of them. With --server it's another program that gets the notifications."""
import json, sys, time
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

SERVICE_NAME, OBJECT_PATH = "org.freedesktop.Notifications", "/org/freedesktop/Notifications"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
if sys.argv[1] == "--server":
    bus_name = dbus.service.BusName(SERVICE_NAME, bus, replace_existing=False, do_not_queue=True)
    GLib.MainLoop().run()


def event_printer(event):
    return lambda notification_id, detail: print(event, notification_id, detail, flush=True)


for signal, event in (("ActionInvoked", "action"), ("NotificationClosed", "closed"), ("NotificationReplied", "replied")):
    bus.add_signal_receiver(event_printer(event), signal, SERVICE_NAME, path=OBJECT_PATH)
notification_server = dbus.Interface(bus.get_object(SERVICE_NAME, OBJECT_PATH, follow_name_owner_changes=True), SERVICE_NAME)
lines = open(sys.argv[1])


def make_picture(size):
    pixels = b"".join(bytes([255, 200 * x // size, 0]) for y in range(size) for x in range(size))
    return dbus.Struct((size, size, size * 3, False, 8, 3, dbus.ByteArray(pixels)), signature="iiibiiay")


def send_new_notifications():
    for line in lines:
        # The bar may still be starting.
        while not bus.name_has_owner(SERVICE_NAME):
            time.sleep(0.05)
        notification = json.loads(line)
        if "close" in notification:
            notification_server.CloseNotification(dbus.UInt32(notification["close"]))
            continue
        hints = dict(notification.get("hints", {}))
        if "urgency" in hints:
            hints["urgency"] = dbus.Byte(hints["urgency"])
        if notification.get("picture"):
            hints["image-data"] = make_picture(64)
        notification_id = notification_server.Notify(notification.get("app", "App"), dbus.UInt32(notification.get("replaces", 0)), notification.get("icon", ""), notification["title"], notification.get("body", ""),
                          dbus.Array(notification.get("actions", []), signature="s"), dbus.Dictionary(hints, signature="sv"), -1)
        print("sent", int(notification_id), flush=True)
    return True


GLib.timeout_add(50, send_new_notifications)
GLib.MainLoop().run()
