"""A stand-in for KDE Connect and the portal's file chooser, on the session's bus. connect.py STATE FILE
STATE: a JSON file, read at every question: {"paired", "reachable", "charge", "charging", "refuses"}. FILE: what the chooser's user chooses.
What it's asked to do is said on stdout. Its people and messages are made up."""
import json, sys, time
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
DAEMON = "org.kde.kdeconnect.daemon"
DEVICE = "org.kde.kdeconnect.device"
TALKS = DEVICE + ".conversations"
ROOT = "/modules/kdeconnect"
HOUR = 3_600_000
started = int(time.time() * 1000)
state = lambda: json.load(open(sys.argv[1]))
said = lambda *what: print(*what, flush=True)


def message(body, number, ago, sent, read, thread, uid, files=0):
    people = dbus.Array([dbus.Struct((number,), signature="s")], signature="(s)")
    files = dbus.Array([dbus.Struct((dbus.Int64(i), "image/png", "", "x"), signature="xsss") for i in range(files)], signature="(xsss)")
    return dbus.Struct((dbus.Int32(1), body, people, dbus.Int64(started - ago), dbus.Int32(2 if sent else 1), dbus.Int32(read),
                        dbus.Int64(thread), dbus.Int32(uid), dbus.Int64(0), files), signature="isa(s)xiixixa(xsss)", variant_level=1)


ADA, BO = "+46701234567", "0707654321"
talks = {7: [message(f"Earlier line {i}", ADA, 5 * HOUR - i * 1000, i % 3 == 0, 1, 7, i) for i in range(1, 25)]
         + [message("Shall we meet at the library at six? I can bring the maps and the old notebook, if you bring the coffee.", ADA, 60_000, False, 0, 7, 40, 1)],
         8: [message("Thanks!", BO, 30 * HOUR, True, 1, 8, 50)]}


class One(dbus.service.Object):
    def __init__(self, path):
        super().__init__(bus, path)
        self.path = path

    @dbus.service.method(PROPERTIES, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        now = state()
        return {"type": "smartphone", "name": "Ada's phone", "isReachable": bool(now["reachable"]), "isPaired": bool(now["paired"]), "verificationKey": "A1B2",
                "charge": dbus.Int32(now["charge"]), "isCharging": bool(now["charging"])}[str(name)]

    @dbus.service.method(DAEMON, in_signature="bb", out_signature="as")
    def devices(self, reachable, paired):
        return dbus.Array(["ada"] if state()["paired"] or not paired else [], signature="s")

    @dbus.service.method(DEVICE)
    def requestPairing(self):
        said("pair")
        json.dump({**state(), "paired": True}, open(sys.argv[1], "w"))

    @dbus.service.method(DEVICE, out_signature="as")
    def loadedPlugins(self):
        return [f"kdeconnect_{part}" for part in ("battery", "findmyphone", "share", "clipboard", "contacts")]

    @dbus.service.method(DAEMON)
    def forceOnNetworkChange(self):
        said("search")

    @dbus.service.method(DEVICE + ".findmyphone")
    def ring(self):
        said("ring")

    @dbus.service.method(DEVICE + ".ping", in_signature="s")
    def sendPing(self, text):
        said("ping", text)

    @dbus.service.method(DEVICE + ".clipboard")
    def sendClipboard(self):
        said("clipboard")

    @dbus.service.method(DEVICE + ".share", in_signature="s")
    def shareText(self, text):
        said("text", text)

    @dbus.service.method(DEVICE + ".share", in_signature="s")
    def shareUrl(self, link):
        said("link", link)

    @dbus.service.method(DEVICE + ".share", in_signature="as")
    def shareUrls(self, links):
        if state()["refuses"]:
            raise dbus.DBusException("not connected")
        said("links", *links)

    @dbus.service.method(TALKS)
    def requestAllConversationThreads(self):
        pass

    @dbus.service.method(TALKS, out_signature="av")
    def activeConversations(self):
        return dbus.Array([all[-1] for all in talks.values()], signature="v")

    @dbus.service.method(TALKS, in_signature="xii")
    def requestConversation(self, thread, start, end):
        def tell():
            for one in talks[int(thread)]:
                self.conversationUpdated(one)
            self.conversationLoaded(thread, len(talks[int(thread)]))
        GLib.timeout_add(300, tell)

    def wrote(self, text, number, thread):
        if state()["refuses"]:
            raise dbus.DBusException("no SIM card")
        said("sms", thread, number, text)
        one = message(text, number, started - int(time.time() * 1000), True, 1, thread, 100 + len(talks.get(thread, [])))
        talks.setdefault(thread, []).append(one)
        GLib.timeout_add(300, lambda: self.conversationUpdated(one))

    @dbus.service.method(TALKS, in_signature="xsav")
    def replyToConversation(self, thread, text, files):
        self.wrote(text, {7: ADA, 8: BO}[int(thread)], int(thread))

    @dbus.service.method(TALKS, in_signature="avsav")
    def sendWithoutConversation(self, numbers, text, files):
        self.wrote(text, str(numbers[0][0]), 9)

    @dbus.service.signal(TALKS, signature="v")
    def conversationUpdated(self, one):
        pass

    @dbus.service.signal(TALKS, signature="xt")
    def conversationLoaded(self, thread, count):
        pass


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, what):
        pass


class Portal(dbus.service.Object):
    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def OpenFile(self, parent, title, options, sender=None):
        said("chooser", title)
        path = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{options['handle_token']}"
        request = Request(bus, path)
        GLib.timeout_add(300, lambda: request.Response(dbus.UInt32(0), {"uris": dbus.Array(["file://" + sys.argv[2].replace(" ", "%20")], signature="s")}))
        return dbus.ObjectPath(path)


DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
names = [dbus.service.BusName(name, bus, replace_existing=True) for name in ("org.kde.kdeconnect", "org.freedesktop.portal.Desktop")]
device = ROOT + "/devices/ada"
there = [One(path) for path in [ROOT, device] + [f"{device}/{part}" for part in ("battery", "findmyphone", "ping", "clipboard", "share")]]
portal = Portal(bus, "/org/freedesktop/portal/desktop")
said("ready")
GLib.MainLoop().run()
