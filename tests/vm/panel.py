"""python3 panel.py HEIGHT: a panel of another program, along the top of the screen. It pushes the bar down."""

import sys
from ctypes import CDLL

CDLL("libgtk4-layer-shell.so")  # It has to be loaded before GTK.

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gtk, Gtk4LayerShell as LayerShell


def open_panel(app):
    window = Gtk.ApplicationWindow(application=app)
    LayerShell.init_for_window(window)
    LayerShell.set_namespace(window, "panel")
    for edge in (LayerShell.Edge.TOP, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
        LayerShell.set_anchor(window, edge, True)
    LayerShell.set_layer(window, LayerShell.Layer.TOP)
    window.set_default_size(1, int(sys.argv[1]))
    LayerShell.auto_exclusive_zone_enable(window)
    window.present()


app = Gtk.Application(application_id="org.example.Panel")
app.connect("activate", open_panel)
app.run(None)
