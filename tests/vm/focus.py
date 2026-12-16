"""What a screen reader is told has the keyboard, a line each time it moves. focus.py >FILE"""
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

Atspi.init()


def on(event):
    if not event.detail1:
        return
    try:
        it = event.source
        if "ostrobar" in (it.get_application().get_name() or "").lower():
            print(it.get_role_name(), it.get_name() or it.get_description() or "(no name)", sep=": ", flush=True)
    except GLib.Error as e:
        print("error:", e.message, flush=True)


listener = Atspi.EventListener.new(on)
listener.register("object:state-changed:focused")
Atspi.event_main()
