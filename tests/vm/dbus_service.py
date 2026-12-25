"""A stand-in for one of the system's services, on the bus DBUS_SYSTEM_BUS_ADDRESS says. dbus_service.py NAME OBJECTS FOLLOWS
OBJECTS: JSON, {path: {interface: {property: value}}}; "/" manages them. FOLLOWS: a file; each line added to it,
[path, interface, {property: value}], changes them, adds an interface, or with null takes it away. What it's asked to do is said on stdout;
BlueZ's Connect and Disconnect take a second. A list of names is UPower's profiles."""
import json, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
OBJECT_MANAGER = "org.freedesktop.DBus.ObjectManager"
BLUEZ_DEVICE_INTERFACE = "org.bluez.Device1"
name, objects, changes_file = sys.argv[1], json.loads(sys.argv[2]), open(sys.argv[3])


def to_dbus(value):
    if isinstance(value, int) and not isinstance(value, bool):
        return dbus.UInt32(value)
    if isinstance(value, list):
        return dbus.Array([{"Profile": name} for name in value], signature="a{sv}")
    return value


def to_dbus_properties(values):
    return dbus.Dictionary({key: to_dbus(value) for key, value in values.items()}, signature="sv")


class ServiceObject(dbus.service.Object):
    def __init__(self, bus, path):
        super().__init__(bus, path)
        self.path = path

    @dbus.service.method(PROPERTIES, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return to_dbus_properties(objects[self.path][interface])

    @dbus.service.method(PROPERTIES, in_signature="ssv")
    def Set(self, interface, name, value):
        print("set", self.path, name, value, flush=True)
        change(self.path, interface, {str(name): bool(value) if isinstance(value, dbus.Boolean) else str(value)})

    @dbus.service.signal(PROPERTIES, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    @dbus.service.method(OBJECT_MANAGER, out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        return {path: {name: to_dbus_properties(values) for name, values in interfaces.items()} for path, interfaces in objects.items() if interfaces}

    @dbus.service.signal(OBJECT_MANAGER, signature="oa{sa{sv}}")
    def InterfacesAdded(self, path, interfaces):
        pass

    @dbus.service.signal(OBJECT_MANAGER, signature="oas")
    def InterfacesRemoved(self, path, names):
        pass

    @dbus.service.method("org.freedesktop.UPower", out_signature="ao")
    def EnumerateDevices(self):
        return [path for path in objects if "/devices/" in path and not path.endswith("DisplayDevice")]

    def set_connected(self, is_connected, done):
        def finish():
            change(self.path, BLUEZ_DEVICE_INTERFACE, {"Connected": is_connected})
            done()
        print("connect" if is_connected else "disconnect", self.path, flush=True)
        GLib.timeout_add(1000, finish)

    @dbus.service.method(BLUEZ_DEVICE_INTERFACE, async_callbacks=("done", "failed"))
    def Connect(self, done, failed):
        self.set_connected(True, done)

    @dbus.service.method(BLUEZ_DEVICE_INTERFACE, async_callbacks=("done", "failed"))
    def Disconnect(self, done, failed):
        self.set_connected(False, done)


def change(path, interface, values):
    if path not in bus_objects:
        objects[path], bus_objects[path] = {}, ServiceObject(bus, path)
    if values is None:
        del objects[path][interface]
        bus_objects["/"].InterfacesRemoved(path, [interface])
    elif interface not in objects[path]:
        objects[path][interface] = values
        bus_objects["/"].InterfacesAdded(path, {interface: to_dbus_properties(values)})
    else:
        objects[path][interface].update(values)
        bus_objects[path].PropertiesChanged(interface, to_dbus_properties(values), [])


def apply_new_changes():
    for line in changes_file:
        change(*json.loads(line))
    return True


DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
bus_name = dbus.service.BusName(name, bus)
bus_objects = {path: ServiceObject(bus, path) for path in objects}
GLib.timeout_add(50, apply_new_changes)
GLib.MainLoop().run()
