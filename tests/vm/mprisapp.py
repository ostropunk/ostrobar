"""A stand-in for a player that isn't MPD (a browser), on the session's bus. mprisapp.py NAME: it plays one track; what it's asked
to do is said on stdout."""
import sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES, PLAYER_INTERFACE, ROOT = "org.freedesktop.DBus.Properties", "org.mpris.MediaPlayer2.Player", "org.mpris.MediaPlayer2"
properties = {
    "PlaybackStatus": "Playing", "CanSeek": True, "Position": dbus.Int64(30_000_000),
    "Metadata": dbus.Dictionary({
        "mpris:trackid": dbus.ObjectPath("/one"), "mpris:length": dbus.Int64(600_000_000),
        "xesam:title": "A video", "xesam:artist": dbus.Array(["Somebody"], signature="s"),
    }, signature="sv"),
}


class Player(dbus.service.Object):
    @dbus.service.method(PROPERTIES, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return properties if interface == PLAYER_INTERFACE else {"Identity": sys.argv[1]}

    @dbus.service.signal(PROPERTIES, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    def set_status(self, status):
        print(status, flush=True)
        properties["PlaybackStatus"] = status
        self.PropertiesChanged(PLAYER_INTERFACE, {"PlaybackStatus": status}, [])

    @dbus.service.method(PLAYER_INTERFACE)
    def Play(self):
        self.set_status("Playing")

    @dbus.service.method(PLAYER_INTERFACE)
    def Pause(self):
        self.set_status("Paused")

    @dbus.service.method(PLAYER_INTERFACE, in_signature="ox")
    def SetPosition(self, track, position):
        print("to", round(position / 1e6), flush=True)


DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
bus_name = dbus.service.BusName(f"{ROOT}.{sys.argv[1]}", bus)
player = Player(bus, "/org/mpris/MediaPlayer2")
GLib.MainLoop().run()
