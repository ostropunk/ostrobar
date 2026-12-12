#!/usr/bin/env python3
"""A stand-in media player for tests: an MPRIS player on the session bus that only says it's playing
(no sound, no real player asked).
    python3 tests/mpris_dummy.py NAME [Playing|Paused|Stopped]
NAME: the part after org.mpris.MediaPlayer2. ("kdeconnect.mpris_test" plays like KDE Connect's mirror
of a phone's player; "ostrobartest" like a player on this computer). Runs until killed.
"""
import sys

from gi.repository import Gio, GLib

XML = """<node>
  <interface name="org.mpris.MediaPlayer2">
    <property name="Identity" type="s" access="read"/>
    <property name="CanQuit" type="b" access="read"/>
    <property name="CanRaise" type="b" access="read"/>
    <property name="HasTrackList" type="b" access="read"/>
    <property name="DesktopEntry" type="s" access="read"/>
    <property name="SupportedUriSchemes" type="as" access="read"/>
    <property name="SupportedMimeTypes" type="as" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="Metadata" type="a{sv}" access="read"/>
    <property name="Position" type="x" access="read"/>
    <property name="Rate" type="d" access="read"/>
    <property name="Volume" type="d" access="read"/>
    <property name="CanPlay" type="b" access="read"/>
    <property name="CanPause" type="b" access="read"/>
    <property name="CanControl" type="b" access="read"/>
    <property name="CanGoNext" type="b" access="read"/>
    <property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanSeek" type="b" access="read"/>
  </interface>
</node>"""


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    name, status = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "Playing")
    props = {
        "Identity": GLib.Variant("s", f"test {name}"), "CanQuit": GLib.Variant("b", False),
        "CanRaise": GLib.Variant("b", False), "HasTrackList": GLib.Variant("b", False),
        "DesktopEntry": GLib.Variant("s", ""), "SupportedUriSchemes": GLib.Variant("as", []),
        "SupportedMimeTypes": GLib.Variant("as", []),
        "PlaybackStatus": GLib.Variant("s", status),
        "Metadata": GLib.Variant("a{sv}", {"mpris:trackid": GLib.Variant("o", "/org/ostrobar/track/1"),
                                           "xesam:title": GLib.Variant("s", "Test tone"),
                                           "xesam:artist": GLib.Variant("as", ["ostrobar tests"])}),
        "Position": GLib.Variant("x", 0), "Rate": GLib.Variant("d", 1.0), "Volume": GLib.Variant("d", 1.0),
        "CanPlay": GLib.Variant("b", True), "CanPause": GLib.Variant("b", True), "CanControl": GLib.Variant("b", True),
        "CanGoNext": GLib.Variant("b", False), "CanGoPrevious": GLib.Variant("b", False), "CanSeek": GLib.Variant("b", False),
    }
    node = Gio.DBusNodeInfo.new_for_xml(XML)
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)

    def get_prop(_c, _s, _p, _i, prop):
        return props.get(prop)

    def call(_c, _s, _p, _i, _m, _a, inv):
        inv.return_value(None)

    for iface in node.interfaces:
        bus.register_object("/org/mpris/MediaPlayer2", iface, call, get_prop, None)
    Gio.bus_own_name_on_connection(bus, f"org.mpris.MediaPlayer2.{name}", Gio.BusNameOwnerFlags.NONE, None, None)

    # (it starts Paused and "presses play" a second later, as a player does: a client may only take
    # "Playing" from the change signal, not from the first read)
    def press():
        props["PlaybackStatus"] = GLib.Variant("s", status)
        bus.emit_signal(None, "/org/mpris/MediaPlayer2", "org.freedesktop.DBus.Properties", "PropertiesChanged",
                        GLib.Variant("(sa{sv}as)", ("org.mpris.MediaPlayer2.Player", {"PlaybackStatus": props["PlaybackStatus"]}, [])))
        return False
    props["PlaybackStatus"] = GLib.Variant("s", "Paused")
    GLib.timeout_add(1000, press)
    GLib.MainLoop().run()


if __name__ == "__main__":
    main()
