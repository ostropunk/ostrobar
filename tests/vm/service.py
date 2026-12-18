"""A stand-in for one of the system's services, on the bus DBUS_SYSTEM_BUS_ADDRESS says. service.py NAME OBJECTS FOLLOWS
OBJECTS: JSON, {path: {interface: {property: value}}}. FOLLOWS: a file; each line added to it, [path, interface, {property: value}], changes them."""
import json, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
name, objects, follows = sys.argv[1], json.loads(sys.argv[2]), open(sys.argv[3])


def typed(value):
    if isinstance(value, int) and not isinstance(value, bool):
        return dbus.UInt32(value)
    return value


def properties(all):
    return dbus.Dictionary({key: typed(value) for key, value in all.items()}, signature="sv")


class One(dbus.service.Object):
    def __init__(self, bus, path):
        super().__init__(bus, path)
        self.path = path

    @dbus.service.method(PROPERTIES, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return properties(objects[self.path][interface])

    @dbus.service.signal(PROPERTIES, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, untold):
        pass


def look():
    for line in follows:
        path, interface, new = json.loads(line)
        objects[path][interface].update(new)
        there[path].PropertiesChanged(interface, properties(new), [])
    return True


DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
owned = dbus.service.BusName(name, bus)
there = {path: One(bus, path) for path in objects}
GLib.timeout_add(50, look)
GLib.MainLoop().run()
