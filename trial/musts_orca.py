"""In the VM: what a screen reader is told by the trial, over AT-SPI. python3 musts_orca.py tree|listen SECONDS"""
import sys, time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib
Atspi.init()
def app():
    d = Atspi.get_desktop(0)
    for i in range(d.get_child_count()):
        a = d.get_child_at_index(i)
        if a and "trial" in (a.get_name() or "").lower(): return a
def walk(a, depth=0):
    try:
        st = a.get_state_set()
        flags = [n for n, s in (("focused", Atspi.StateType.FOCUSED), ("focusable", Atspi.StateType.FOCUSABLE), ("checked", Atspi.StateType.CHECKED)) if st.contains(s)]
        if st.contains(Atspi.StateType.SHOWING) or depth < 2:
            print("  " * depth + a.get_role_name(), repr(a.get_name()), *flags)
            for i in range(a.get_child_count()):
                c = a.get_child_at_index(i)
                if c: walk(c, depth + 1)
    except GLib.Error as e: print("  " * depth, "error", e.message)
if sys.argv[1] == "tree":
    a = app(); walk(a) if a else print("NOT ON THE BUS")
else:
    def on(e):
        s = e.source
        print(e.type, s.get_role_name(), repr(s.get_name()), "any=", repr(e.any_data), flush=True)
    l = Atspi.EventListener.new(on)
    for t in ("object:state-changed:focused", "object:text-changed", "object:value-changed", "object:property-change:accessible-value"): l.register(t)
    GLib.timeout_add_seconds(int(sys.argv[2]), Atspi.event_quit); Atspi.event_main()
