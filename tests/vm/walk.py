"""Asks the bar for all its parts, as a screen reader does when it starts, and prints how many there are."""
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def count_parts(part, depth=0):
    if part is None or depth > 40:
        return 0
    try:
        part.get_name(), part.get_role_name()
        return 1 + sum(count_parts(part.get_child_at_index(index), depth + 1) for index in range(part.get_child_count()))
    except GLib.Error:
        return 0


desktop = Atspi.get_desktop(0)
apps = [desktop.get_child_at_index(index) for index in range(desktop.get_child_count())]
print(sum(count_parts(app) for app in apps if app and (app.get_name() or "").lower() == "ostrobar"))
