"""A stand-in for something that plays. player.py NAME STATE FILE: what it's told goes into FILE, a line each."""
import sys
from gi.repository import Gio, GLib

name, state, heard = sys.argv[1:]
XML = """<node><interface name='org.mpris.MediaPlayer2.Player'><method name='Pause'/><method name='Play'/>
<property name='PlaybackStatus' type='s' access='read'/></interface></node>"""


def told(_bus, _who, _path, _interface, method, _args, call):
    global state
    state = "Playing" if method == "Play" else "Paused"
    with open(heard, "a") as f:
        print(name, method, file=f)
    call.return_value(None)


def own(bus, _name):
    interface = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
    bus.register_object("/org/mpris/MediaPlayer2", interface, told, lambda *_: GLib.Variant("s", state), None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.mpris.MediaPlayer2." + name, 0, own, None, None)
GLib.MainLoop().run()
