"""A stand-in for KDE Connect and the portal's file chooser, on the session's bus. fake_kde_connect.py STATE FILE
STATE: a JSON file, read at every question: {"paired", "reachable", "charge", "charging", "refuses"}. FILE: what the chooser's user chooses.
What it's asked to do is said on stdout. Its people and messages are made up."""
import json, sys, time
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
DAEMON = "org.kde.kdeconnect.daemon"
DEVICE_INTERFACE = "org.kde.kdeconnect.device"
CONVERSATIONS = DEVICE_INTERFACE + ".conversations"
ROOT = "/modules/kdeconnect"
HOUR_MS = 3_600_000
started_ms = int(time.time() * 1000)
read_state = lambda: json.load(open(sys.argv[1]))
log_call = lambda *words: print(*words, flush=True)


def message(body, number, age_ms, is_sent, is_read, conversation_id, message_id, files=0):
    people = dbus.Array([dbus.Struct((number,), signature="s")], signature="(s)")
    files = dbus.Array([dbus.Struct((dbus.Int64(i), "image/png", "", "x"), signature="xsss") for i in range(files)], signature="(xsss)")
    return dbus.Struct((dbus.Int32(1), body, people, dbus.Int64(started_ms - age_ms), dbus.Int32(2 if is_sent else 1), dbus.Int32(is_read),
                        dbus.Int64(conversation_id), dbus.Int32(message_id), dbus.Int64(0), files), signature="isa(s)xiixixa(xsss)", variant_level=1)


ADA_NUMBER, BO_NUMBER = "+46701234567", "0707654321"
conversations = {7: [message(f"Earlier line {i}", ADA_NUMBER, 5 * HOUR_MS - i * 1000, i % 3 == 0, 1, 7, i) for i in range(1, 25)]
         + [message("Shall we meet at the library at six? I can bring the maps and the old notebook, if you bring the coffee.", ADA_NUMBER, 60_000, False, 0, 7, 40, 1)],
         8: [message("Thanks!", BO_NUMBER, 30 * HOUR_MS, True, 1, 8, 50)]}


class KdeConnectObject(dbus.service.Object):
    def __init__(self, path):
        super().__init__(bus, path)
        self.path = path

    @dbus.service.method(PROPERTIES, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        state = read_state()
        return {"type": "smartphone", "name": "Ada's phone", "isReachable": bool(state["reachable"]), "isPaired": bool(state["paired"]), "verificationKey": "A1B2",
                "charge": dbus.Int32(state["charge"]), "isCharging": bool(state["charging"])}[str(name)]

    @dbus.service.method(DAEMON, in_signature="bb", out_signature="as")
    def devices(self, reachable, paired):
        return dbus.Array(["ada"] if read_state()["paired"] or not paired else [], signature="s")

    @dbus.service.method(DEVICE_INTERFACE)
    def requestPairing(self):
        log_call("pair")
        json.dump({**read_state(), "paired": True}, open(sys.argv[1], "w"))

    @dbus.service.method(DEVICE_INTERFACE, out_signature="as")
    def loadedPlugins(self):
        return [f"kdeconnect_{plugin}" for plugin in ("battery", "findmyphone", "share", "clipboard", "contacts")]

    @dbus.service.method(DAEMON)
    def forceOnNetworkChange(self):
        log_call("search")

    @dbus.service.method(DEVICE_INTERFACE + ".findmyphone")
    def ring(self):
        log_call("ring")

    @dbus.service.method(DEVICE_INTERFACE + ".ping", in_signature="s")
    def sendPing(self, text):
        log_call("ping", text)

    @dbus.service.method(DEVICE_INTERFACE + ".clipboard")
    def sendClipboard(self):
        log_call("clipboard")

    @dbus.service.method(DEVICE_INTERFACE + ".share", in_signature="s")
    def shareText(self, text):
        log_call("text", text)

    @dbus.service.method(DEVICE_INTERFACE + ".share", in_signature="s")
    def shareUrl(self, link):
        log_call("link", link)

    @dbus.service.method(DEVICE_INTERFACE + ".share", in_signature="as")
    def shareUrls(self, links):
        if read_state()["refuses"]:
            raise dbus.DBusException("not connected")
        log_call("links", *links)

    @dbus.service.method(CONVERSATIONS)
    def requestAllConversationThreads(self):
        pass

    @dbus.service.method(CONVERSATIONS, out_signature="av")
    def activeConversations(self):
        return dbus.Array([messages[-1] for messages in conversations.values()], signature="v")

    @dbus.service.method(CONVERSATIONS, in_signature="xii")
    def requestConversation(self, conversation_id, start, end):
        def send_messages():
            for sms in conversations[int(conversation_id)]:
                self.conversationUpdated(sms)
            self.conversationLoaded(conversation_id, len(conversations[int(conversation_id)]))
        GLib.timeout_add(300, send_messages)

    def send_sms(self, text, number, conversation_id):
        if read_state()["refuses"]:
            raise dbus.DBusException("no SIM card")
        log_call("sms", conversation_id, number, text)
        sms = message(text, number, started_ms - int(time.time() * 1000), True, 1, conversation_id, 100 + len(conversations.get(conversation_id, [])))
        conversations.setdefault(conversation_id, []).append(sms)
        GLib.timeout_add(300, lambda: self.conversationUpdated(sms))

    @dbus.service.method(CONVERSATIONS, in_signature="xsav")
    def replyToConversation(self, conversation_id, text, files):
        self.send_sms(text, {7: ADA_NUMBER, 8: BO_NUMBER}[int(conversation_id)], int(conversation_id))

    @dbus.service.method(CONVERSATIONS, in_signature="avsav")
    def sendWithoutConversation(self, numbers, text, files):
        self.send_sms(text, str(numbers[0][0]), 9)

    @dbus.service.signal(CONVERSATIONS, signature="v")
    def conversationUpdated(self, sms):
        pass

    @dbus.service.signal(CONVERSATIONS, signature="xt")
    def conversationLoaded(self, conversation_id, count):
        pass


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass


class Portal(dbus.service.Object):
    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def OpenFile(self, parent, title, options, sender=None):
        log_call("chooser", title)
        path = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{options['handle_token']}"
        request = Request(bus, path)
        GLib.timeout_add(300, lambda: request.Response(dbus.UInt32(0), {"uris": dbus.Array(["file://" + sys.argv[2].replace(" ", "%20")], signature="s")}))
        return dbus.ObjectPath(path)


DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
bus_names = [dbus.service.BusName(name, bus, replace_existing=True) for name in ("org.kde.kdeconnect", "org.freedesktop.portal.Desktop")]
device = ROOT + "/devices/ada"
device_objects = [KdeConnectObject(path) for path in [ROOT, device] + [f"{device}/{plugin}" for plugin in ("battery", "findmyphone", "ping", "clipboard", "share")]]
portal = Portal(bus, "/org/freedesktop/portal/desktop")
log_call("ready")
GLib.MainLoop().run()
