"""What a screen reader is told has the keyboard, a line each time it moves or is called something else; what it has to
say besides its name, "more: …"; and what's announced, "said: …". focus.py >FILE"""
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

Atspi.init()


def on(event):
    if event.type.startswith("object:state") and not event.detail1:
        return
    try:
        it = event.source
        if not it.get_state_set().contains(Atspi.StateType.FOCUSED):
            return
        if "ostrobar" in (it.get_application().get_name() or "").lower():
            print(it.get_role_name(), it.get_name() or it.get_description() or "(no name)", sep=": ", flush=True)
            if it.get_name() and it.get_description():
                print("more", it.get_description(), sep=": ", flush=True)
    except GLib.Error as e:
        print("error:", e.message, flush=True)


def announced(event):
    print("said", event.any_data, sep=": ", flush=True)


listener = Atspi.EventListener.new(on)
listener.register("object:state-changed:focused")
listener.register("object:property-change:accessible-name")
others = Atspi.EventListener.new(announced)
others.register("object:announcement")
Atspi.event_main()
