"""As a screen reader that runs: Orca's name on the session's bus, and nothing else. Says "there" when it has it."""
from gi.repository import Gio, GLib

Gio.bus_own_name(Gio.BusType.SESSION, "org.gnome.Orca1.Service", Gio.BusNameOwnerFlags.NONE,
                 None, lambda *_: print("there", flush=True), None)
GLib.MainLoop().run()
