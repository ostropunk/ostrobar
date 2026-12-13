#!/usr/bin/env python3
"""A stand-in tray app for tests: one tray icon (a StatusNotifierItem) with a menu (DBusMenu), no app
behind it. Its menu: "Open", a line, "Options" (a submenu: "Notify", a check mark, on), "_Quit".
What it's asked is printed on stdout, one line each: "activate", "clicked <label>".
    python3 tests/tray_dummy.py [TITLE] [--no-menu]
TITLE: its name (default "Tray test"); --no-menu: an icon without a menu (only its action). Registers with the tray's watcher (the bar's); runs until killed.
"""
import os
import sys

from gi.repository import Gio, GLib

NO_MENU = "--no-menu" in sys.argv
args = [a for a in sys.argv[1:] if a != "--no-menu"]
TITLE = args[0] if args else "Tray test"

ITEM_XML = """<node><interface name="org.kde.StatusNotifierItem">
  <property name="Category" type="s" access="read"/><property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/><property name="Status" type="s" access="read"/>
  <property name="IconName" type="s" access="read"/><property name="ItemIsMenu" type="b" access="read"/>
  <property name="Menu" type="o" access="read"/>
  <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
  <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>"""

MENU_XML = """<node><interface name="com.canonical.dbusmenu">
  <property name="Version" type="u" access="read"/><property name="TextDirection" type="s" access="read"/>
  <property name="Status" type="s" access="read"/><property name="IconThemePath" type="as" access="read"/>
  <method name="GetLayout"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
    <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/></method>
  <method name="GetGroupProperties"><arg type="ai" direction="in"/><arg type="as" direction="in"/>
    <arg type="a(ia{sv})" direction="out"/></method>
  <method name="GetProperty"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
  <method name="Event"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/><arg type="u" direction="in"/></method>
  <method name="EventGroup"><arg type="a(isvu)" direction="in"/><arg type="ai" direction="out"/></method>
  <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
  <method name="AboutToShowGroup"><arg type="ai" direction="in"/><arg type="ai" direction="out"/><arg type="ai" direction="out"/></method>
  <signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
  <signal name="ItemsPropertiesUpdated"><arg type="a(ia{sv})"/><arg type="a(ias)"/></signal>
</interface></node>"""

# id → (properties, children)
MENU = {
    0: ({"children-display": GLib.Variant("s", "submenu")}, [1, 2, 3, 5]),
    1: ({"label": GLib.Variant("s", "Open")}, []),
    2: ({"type": GLib.Variant("s", "separator")}, []),
    3: ({"label": GLib.Variant("s", "Options"), "children-display": GLib.Variant("s", "submenu")}, [4]),
    4: ({"label": GLib.Variant("s", "Notify"), "toggle-type": GLib.Variant("s", "checkmark"),
         "toggle-state": GLib.Variant("i", 1)}, []),
    5: ({"label": GLib.Variant("s", "_Quit")}, []),
}


def say(line):
    print(line, flush=True)


def layout(i, depth):
    props, kids = MENU[i]
    sub = [GLib.Variant("(ia{sv}av)", layout(k, depth - 1)) for k in kids] if depth != 0 else []
    return (i, props, sub)


def on_item(conn, sender, path, iface, method, params, inv):
    if method == "Activate":
        say("activate")
    inv.return_value(None)


def get_item(conn, sender, path, iface, prop):
    if prop == "Menu" and NO_MENU:
        return GLib.Variant("o", "/NO_DBUSMENU")
    return {"Category": GLib.Variant("s", "ApplicationStatus"), "Id": GLib.Variant("s", "traytest"),
            "Title": GLib.Variant("s", TITLE), "Status": GLib.Variant("s", "Active"),
            "IconName": GLib.Variant("s", "application-x-executable"), "ItemIsMenu": GLib.Variant("b", False),
            "Menu": GLib.Variant("o", "/MenuBar"),
            "ToolTip": GLib.Variant("(sa(iiay)ss)", ("", [], TITLE, ""))}[prop]


def on_menu(conn, sender, path, iface, method, params, inv):
    a = params.unpack()
    if method == "GetLayout":
        inv.return_value(GLib.Variant("(u(ia{sv}av))", (1, layout(a[0], a[1]))))
    elif method == "GetGroupProperties":
        inv.return_value(GLib.Variant("(a(ia{sv}))", ([(i, MENU[i][0]) for i in a[0] if i in MENU],)))
    elif method == "GetProperty":
        inv.return_value(GLib.Variant("(v)", (MENU[a[0]][0].get(a[1], GLib.Variant("s", "")),)))
    elif method == "Event":
        if a[1] == "clicked":
            say("clicked " + MENU[a[0]][0].get("label", GLib.Variant("s", "?")).unpack())
        inv.return_value(None)
    elif method == "EventGroup":
        for i, ev, _, _ in a[0]:
            if ev == "clicked":
                say("clicked " + MENU[i][0].get("label", GLib.Variant("s", "?")).unpack())
        inv.return_value(GLib.Variant("(ai)", ([],)))
    elif method == "AboutToShow":
        inv.return_value(GLib.Variant("(b)", (False,)))
    elif method == "AboutToShowGroup":
        inv.return_value(GLib.Variant("(aiai)", ([], [])))
    else:
        inv.return_value(None)


def get_menu(conn, sender, path, iface, prop):
    return {"Version": GLib.Variant("u", 3), "TextDirection": GLib.Variant("s", "ltr"),
            "Status": GLib.Variant("s", "normal"), "IconThemePath": GLib.Variant("as", [])}[prop]


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object("/StatusNotifierItem", Gio.DBusNodeInfo.new_for_xml(ITEM_XML).interfaces[0], on_item, get_item, None)
if not NO_MENU:
    bus.register_object("/MenuBar", Gio.DBusNodeInfo.new_for_xml(MENU_XML).interfaces[0], on_menu, get_menu, None)
name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"


def acquired(conn, n):
    conn.call("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher",
              "RegisterStatusNotifierItem", GLib.Variant("(s)", (n,)), None, Gio.DBusCallFlags.NONE, -1, None, None)
    say("ready")


Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, acquired, None)
GLib.MainLoop().run()
