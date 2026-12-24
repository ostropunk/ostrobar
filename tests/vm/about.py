"""What a screen reader is told about the thing that has the keyboard, besides its name: whether it opens a card, whether that is
open, its place in a list, and its description. about.py"""
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

Atspi.init()


def focused(it):
    """Finds the focused thing in it, or returns None."""
    if it.get_state_set().contains(Atspi.StateType.FOCUSED) and it.get_role_name() not in ("frame", "window"):
        return it
    for i in range(it.get_child_count()):
        child = it.get_child_at_index(i)
        if child and (found := focused(child)):
            return found
    return None


desktop = Atspi.get_desktop(0)
apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
it = next((found for app in apps if app and "ostrobar" in (app.get_name() or "").lower() and (found := focused(app))), None)
said = []
if it:
    states, more = it.get_state_set(), it.get_attributes()
    said += ["opens a card"] if states.contains(Atspi.StateType.HAS_POPUP) else []
    if states.contains(Atspi.StateType.EXPANDABLE):
        said.append("open" if states.contains(Atspi.StateType.EXPANDED) else "closed")
    said += [f"{more['posinset']} of {more['setsize']}"] if "posinset" in more else []
    said += [it.get_description()] if it.get_description() else []
print(", ".join(said) or "nothing more")
