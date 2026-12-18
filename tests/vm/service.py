"""A stand-in for one of the system's services, on the bus DBUS_SYSTEM_BUS_ADDRESS says. service.py NAME OBJECTS FOLLOWS
OBJECTS: JSON, {path: {interface: {property: value}}}; "/" manages them. FOLLOWS: a file; each line added to it,
[path, interface, {property: value}], changes them, adds an interface, or with null takes it away. What it's asked to do is said on stdout;
BlueZ's Connect and Disconnect take a second. A list of names is UPower's profiles."""
import json, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
MANAGER = "org.freedesktop.DBus.ObjectManager"
DEVICE = "org.bluez.Device1"
name, objects, follows = sys.argv[1], json.loads(sys.argv[2]), open(sys.argv[3])


def typed(value):
    if isinstance(value, int) and not isinstance(value, bool):
        return dbus.UInt32(value)
    if isinstance(value, list):
        return dbus.Array([{"Profile": name} for name in value], signature="a{sv}")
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

    @dbus.service.method(PROPERTIES, in_signature="ssv")
    def Set(self, interface, name, value):
        print("set", self.path, name, value, flush=True)
        change(self.path, interface, {str(name): bool(value) if isinstance(value, dbus.Boolean) else str(value)})

    @dbus.service.signal(PROPERTIES, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, untold):
        pass

    @dbus.service.method(MANAGER, out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        return {path: {name: properties(its) for name, its in all.items()} for path, all in objects.items() if all}

    @dbus.service.signal(MANAGER, signature="oa{sa{sv}}")
    def InterfacesAdded(self, path, all):
        pass

    @dbus.service.signal(MANAGER, signature="oas")
    def InterfacesRemoved(self, path, names):
        pass

    @dbus.service.method("org.freedesktop.UPower", out_signature="ao")
    def EnumerateDevices(self):
        return [path for path in objects if "/devices/" in path and not path.endswith("DisplayDevice")]

    def connects(self, to, done):
        def then():
            change(self.path, DEVICE, {"Connected": to})
            done()
        print("connect" if to else "disconnect", self.path, flush=True)
        GLib.timeout_add(1000, then)

    @dbus.service.method(DEVICE, async_callbacks=("done", "failed"))
    def Connect(self, done, failed):
        self.connects(True, done)

    @dbus.service.method(DEVICE, async_callbacks=("done", "failed"))
    def Disconnect(self, done, failed):
        self.connects(False, done)


def change(path, interface, new):
    if path not in there:
        objects[path], there[path] = {}, One(bus, path)
    if new is None:
        del objects[path][interface]
        there["/"].InterfacesRemoved(path, [interface])
    elif interface not in objects[path]:
        objects[path][interface] = new
        there["/"].InterfacesAdded(path, {interface: properties(new)})
    else:
        objects[path][interface].update(new)
        there[path].PropertiesChanged(interface, properties(new), [])


def look():
    for line in follows:
        change(*json.loads(line))
    return True


DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
owned = dbus.service.BusName(name, bus)
there = {path: One(bus, path) for path in objects}
GLib.timeout_add(50, look)
GLib.MainLoop().run()
