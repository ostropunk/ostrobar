"""A stand-in for something that plays. player.py NAME STATE FILE: what it's told goes into FILE, a line each."""
import sys
from gi.repository import Gio, GLib

name, state, log_path = sys.argv[1:]
XML = """<node><interface name='org.mpris.MediaPlayer2.Player'><method name='Pause'/><method name='Play'/>
<property name='PlaybackStatus' type='s' access='read'/></interface></node>"""


def handle_call(_bus, _sender, _path, _interface, method, _args, invocation):
    global state
    state = "Playing" if method == "Play" else "Paused"
    with open(log_path, "a") as log_file:
        print(name, method, file=log_file)
    invocation.return_value(None)


def register_player(bus, _name):
    interface = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
    bus.register_object("/org/mpris/MediaPlayer2", interface, handle_call, lambda *_: GLib.Variant("s", state), None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.mpris.MediaPlayer2." + name, 0, register_player, None, None)
GLib.MainLoop().run()
