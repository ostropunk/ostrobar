"""A stand-in for an app with a tray icon, on the session's bus. trayapp.py ID JSON [FOLLOWS]
JSON: properties of its StatusNotifierItem that aren't as here. What's done with it is said on stdout. FOLLOWS: a file;
each line added to it, {property: value}, changes them; null ends it."""
import json, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ITEM, MENU = "org.kde.StatusNotifierItem", "com.canonical.dbusmenu"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
its = {"Id": sys.argv[1], "Title": sys.argv[1].title(), "Status": "Active", "IconName": "", "Menu": "/Menu", "ItemIsMenu": False, **json.loads(sys.argv[2])}
muted = False


def pixmap():
    """An orange square, 22 and 64 wide."""
    sizes = [(n, n, dbus.ByteArray(bytes([255, 240, 160, 40]) * n * n)) for n in (22, 64)]
    return dbus.Array(sizes, signature="(iiay)")


def typed(name, value):
    if name == "ToolTip":
        return dbus.Struct(("", dbus.Array([], signature="(iiay)"), value, ""), signature="sa(iiay)ss")
    return dbus.ObjectPath(value) if name == "Menu" else value


def entry(id, children=(), **props):
    props = {key.replace("_", "-"): value for key, value in props.items()}
    return dbus.Struct((dbus.Int32(id), dbus.Dictionary(props, signature="sv"), dbus.Array(children, signature="v")), signature="ia{sv}av")


class Icon(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        all = {name: typed(name, value) for name, value in its.items() if value != ""}
        if not its["IconName"]:
            all["IconPixmap"] = pixmap()
        return dbus.Dictionary(all, signature="sv")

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
        more = [entry(6, label="Deep")]
        return 1, entry(0, [
            entry(1, label="_Show window", icon_name="kitty"), entry(2, type="separator"),
            entry(3, label="Mute", toggle_type="checkmark", toggle_state=dbus.Int32(muted)),
            entry(4, label="Not now", enabled=False), entry(5, more, label="More", children_display="submenu"),
            entry(7, label="Quit")], children_display="submenu")

    @dbus.service.method(MENU, in_signature="i", out_signature="b")
    def AboutToShow(self, id):
        return False

    @dbus.service.method(MENU, in_signature="isvu")
    def Event(self, id, what, data, time):
        global muted
        print(what, id, flush=True)
        if what == "clicked" and id == 3:
            muted = not muted
            self.LayoutUpdated(2, 0)

    @dbus.service.signal(MENU, signature="ui")
    def LayoutUpdated(self, revision, parent):
        pass


def register(owner):
    if owner:
        watcher = bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
        watcher.RegisterStatusNotifierItem(bus.get_unique_name(), dbus_interface="org.kde.StatusNotifierWatcher", ignore_reply=True)


def look():
    for line in follows:
        new = json.loads(line)
        if new is None:
            loop.quit()
        else:
            its.update(new)
            icon.NewIcon()
    return True


icon, menu = Icon(bus, "/StatusNotifierItem"), Menu(bus, "/Menu")
bus.watch_name_owner("org.kde.StatusNotifierWatcher", register)
loop = GLib.MainLoop()
if len(sys.argv) > 3:
    follows = open(sys.argv[3])
    GLib.timeout_add(50, look)
loop.run()
