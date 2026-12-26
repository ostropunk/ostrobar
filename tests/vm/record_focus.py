"""What a screen reader is told has the keyboard, a line each time it moves or is called something else; what it has to
say besides its name, "more: …"; and what's announced, "said: …". record_focus.py READY_FILE >FILE. It writes "yes" to
READY_FILE when it listens."""
import sys

import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

Atspi.init()


def print_focus(event):
    if event.type.startswith("object:state") and not event.detail1:
        return
    try:
        element = event.source
        if not element.get_state_set().contains(Atspi.StateType.FOCUSED):
            return
        if "ostrobar" in (element.get_application().get_name() or "").lower():
            print(element.get_role_name(), element.get_name() or element.get_description() or "(no name)", sep=": ", flush=True)
            if element.get_name() and element.get_description():
                print("more", element.get_description(), sep=": ", flush=True)
    except GLib.Error as e:
        print("error:", e.message, flush=True)


def print_announcement(event):
    print("said", event.any_data, sep=": ", flush=True)


focus_listener = Atspi.EventListener.new(print_focus)
focus_listener.register("object:state-changed:focused")
focus_listener.register("object:property-change:accessible-name")
announcement_listener = Atspi.EventListener.new(print_announcement)
announcement_listener.register("object:announcement")
GLib.idle_add(lambda: print("yes", file=open(sys.argv[1], "w"), flush=True))
Atspi.event_main()
