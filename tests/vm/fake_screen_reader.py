"""As a screen reader that runs: its name on the session's bus (Orca's, unless another is given), and nothing else.
Says "there" when it has it. fake_screen_reader.py [NAME]"""
import sys

from gi.repository import Gio, GLib

Gio.bus_own_name(Gio.BusType.SESSION, sys.argv[1] if len(sys.argv) > 1 else "org.gnome.Orca1.Service", Gio.BusNameOwnerFlags.NONE,
                 None, lambda *_: print("there", flush=True), None)
GLib.MainLoop().run()
