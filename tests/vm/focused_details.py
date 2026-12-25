"""What a screen reader is told about the thing that has the keyboard, besides its name: whether it opens a card, whether that is
open, its place in a list, and its description. focused_details.py [--state | --text]
--state prints only "on" or "off", for a switch. --text prints only what is written in a field, as a screen reader gets it."""
import sys

import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

Atspi.init()


def focused(element):
    """Finds the focused thing in it, or returns None."""
    if element.get_state_set().contains(Atspi.StateType.FOCUSED) and element.get_role_name() not in ("frame", "window"):
        return element
    for i in range(element.get_child_count()):
        child = element.get_child_at_index(i)
        if child and (found := focused(child)):
            return found
    return None


desktop = Atspi.get_desktop(0)
apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
element = next((found for app in apps if app and "ostrobar" in (app.get_name() or "").lower() and (found := focused(app))), None)
details = []
if element and sys.argv[1:] == ["--state"]:
    details.append("on" if element.get_state_set().contains(Atspi.StateType.CHECKED) else "off")
elif element and sys.argv[1:] == ["--text"]:
    field_text = element.get_text_iface()
    details.append(Atspi.Text.get_text(field_text, 0, Atspi.Text.get_character_count(field_text)) if field_text else "no text")
elif element:
    states, attributes = element.get_state_set(), element.get_attributes()
    details += ["opens a card"] if states.contains(Atspi.StateType.HAS_POPUP) else []
    if states.contains(Atspi.StateType.EXPANDABLE):
        details.append("open" if states.contains(Atspi.StateType.EXPANDED) else "closed")
    details += [f"{attributes['posinset']} of {attributes['setsize']}"] if "posinset" in attributes else []
    details += [element.get_description()] if element.get_description() else []
print(", ".join(details) or "nothing more")
