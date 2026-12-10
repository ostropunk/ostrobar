"""What a screen reader (Orca) gets of the bar: its AT-SPI tree, role and name, read from the
accessibility bus.

    python3 tests/accessibility_tree.py [app] [depth]      app: a part of its name (default quickshell)

Qt only shows its tree while a screen reader runs; without one, start the bar with
QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 for the test (tests/README.md, "Screen readers").
Needs python-jeepney."""
import sys
from jeepney import DBusAddress, new_method_call, Properties
from jeepney.io.blocking import open_dbus_connection
want = sys.argv[1] if len(sys.argv) > 1 else "quickshell"
maxd = int(sys.argv[2]) if len(sys.argv) > 2 else 12
s = open_dbus_connection(bus="SESSION")
addr = s.send_and_get_reply(new_method_call(DBusAddress("/org/a11y/bus", "org.a11y.Bus", "org.a11y.Bus"), "GetAddress")).body[0]
import jeepney.io.blocking as b
a = b.open_dbus_connection(bus=addr)
def call(bus, path, iface, method, sig=None, *args):
    m = new_method_call(DBusAddress(path, bus, iface), method, sig, args) if sig else new_method_call(DBusAddress(path, bus, iface), method)
    return a.send_and_get_reply(m, timeout=5).body
def prop(bus, path, name):
    return a.send_and_get_reply(Properties(DBusAddress(path, bus, "org.a11y.atspi.Accessible")).get(name), timeout=5).body[0][1]
apps = call("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root", "org.a11y.atspi.Accessible", "GetChildren")[0]
for bus, path in apps:
    try: n = prop(bus, path, "Name")
    except Exception: continue
    if want.lower() not in n.lower(): continue
    print("app:", n)
    def walk(bus, path, d):
        try:
            role = call(bus, path, "org.a11y.atspi.Accessible", "GetRoleName")[0]
            name = prop(bus, path, "Name")
            kids = call(bus, path, "org.a11y.atspi.Accessible", "GetChildren")[0]
        except Exception as e:
            return
        if role not in ("filler", "panel", "unknown") or name:
            print("  " * d + f"{role}: {name}")
        if d < maxd:
            for kb, kp in kids: walk(kb, kp, d + 1)
    walk(bus, path, 0)
