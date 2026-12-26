"""python3 lock_screen.py SECONDS: locks the screen with a green picture, and unlocks it by itself after this time."""

import sys
from ctypes import CDLL

CDLL("libgtk4-layer-shell.so")  # It has to be loaded before GTK.

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4SessionLock", "1.0")
from gi.repository import Gdk, GLib, Gtk, Gtk4SessionLock as SessionLock

Gtk.init()
main_loop = GLib.MainLoop()
display = Gdk.Display.get_default()
style = Gtk.CssProvider()
style.load_from_string("window { background: #00ff00; }")
Gtk.StyleContext.add_provider_for_display(display, style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


def unlock():
    lock.unlock()
    display.sync()
    main_loop.quit()


def on_locked(_lock):
    print("locked", flush=True)
    GLib.timeout_add_seconds(int(sys.argv[1]), unlock)


lock = SessionLock.Instance()
lock.connect("locked", on_locked)
lock.connect("failed", lambda _lock: (print("failed", flush=True), main_loop.quit()))
lock.lock()
for monitor in display.get_monitors():
    lock.assign_window_to_monitor(Gtk.Window(), monitor)
main_loop.run()
