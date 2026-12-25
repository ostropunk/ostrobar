"""A stand-in for an app with a tray icon, on the session's bus. trayapp.py ID JSON [FOLLOWS]
JSON: properties of its StatusNotifierItem that aren't as here. What's done with it is said on stdout. FOLLOWS: a file;
each line added to it, {property: value}, changes them; null ends it."""
import json, sys, zlib
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ITEM, MENU = "org.kde.StatusNotifierItem", "com.canonical.dbusmenu"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
item_properties = {"Id": sys.argv[1], "Title": sys.argv[1].title(), "Status": "Active", "IconName": "", "Menu": "/Menu", "ItemIsMenu": False, **json.loads(sys.argv[2])}
is_muted = False


def pixmap():
    """A square, 22 and 64 wide, in a colour that only this app has."""
    color = [255, *zlib.crc32(sys.argv[1].encode()).to_bytes(4, "big")[:3]]
    pictures = [(size, size, dbus.ByteArray(bytes(color) * size * size)) for size in (22, 64)]
    return dbus.Array(pictures, signature="(iiay)")


def to_dbus(name, value):
    if name == "ToolTip":
        return dbus.Struct(("", dbus.Array([], signature="(iiay)"), value, ""), signature="sa(iiay)ss")
    return dbus.ObjectPath(value) if name == "Menu" else value


def menu_entry(entry_id, children=(), **properties):
    properties = {key.replace("_", "-"): value for key, value in properties.items()}
    return dbus.Struct((dbus.Int32(entry_id), dbus.Dictionary(properties, signature="sv"), dbus.Array(children, signature="v")), signature="ia{sv}av")


class Icon(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        properties = {name: to_dbus(name, value) for name, value in item_properties.items() if value != ""}
        if not item_properties["IconName"]:
            properties["IconPixmap"] = pixmap()
        return dbus.Dictionary(properties, signature="sv")

    @dbus.service.method(ITEM, in_signature="ii")
    def Activate(self, x, y):
        print("activate", flush=True)

    @dbus.service.method(ITEM, in_signature="ii")
    def SecondaryActivate(self, x, y):
        print("second", flush=True)

    @dbus.service.signal(ITEM)
    def NewIcon(self):
        pass


class Menu(dbus.service.Object):
    @dbus.service.method(MENU, in_signature="iias", out_signature="u(ia{sv}av)")
    def GetLayout(self, parent, depth, names):
        submenu = [menu_entry(6, label="Deep")]
        return 1, menu_entry(0, [
            menu_entry(1, label="_Show window", icon_name="kitty"), menu_entry(2, type="separator"),
            menu_entry(3, label="Mute", toggle_type="checkmark", toggle_state=dbus.Int32(is_muted)),
            menu_entry(4, label="Not now", enabled=False), menu_entry(5, submenu, label="More", children_display="submenu"),
            menu_entry(7, label="Quit")], children_display="submenu")

    @dbus.service.method(MENU, in_signature="i", out_signature="b")
    def AboutToShow(self, entry_id):
        return False

    @dbus.service.method(MENU, in_signature="isvu")
    def Event(self, entry_id, event, data, time):
        global is_muted
        print(event, entry_id, flush=True)
        if event == "clicked" and entry_id == 3:
            is_muted = not is_muted
            self.LayoutUpdated(2, 0)

    @dbus.service.signal(MENU, signature="ui")
    def LayoutUpdated(self, revision, parent):
        pass


def register(owner):
    if owner:
        watcher = bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
        watcher.RegisterStatusNotifierItem(bus.get_unique_name(), dbus_interface="org.kde.StatusNotifierWatcher", ignore_reply=True)


def apply_new_changes():
    for line in changes_file:
        changes = json.loads(line)
        if changes is None:
            loop.quit()
        else:
            item_properties.update(changes)
            icon.NewIcon()
    return True


icon, menu = Icon(bus, "/StatusNotifierItem"), Menu(bus, "/Menu")
bus.watch_name_owner("org.kde.StatusNotifierWatcher", register)
loop = GLib.MainLoop()
if len(sys.argv) > 3:
    changes_file = open(sys.argv[3])
    GLib.timeout_add(50, apply_new_changes)
loop.run()
