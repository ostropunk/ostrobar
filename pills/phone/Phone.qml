pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// The phone through KDE Connect (kdeconnectd): battery, ring it, send it files / the clipboard, and
// its SMS (scripts/phone.py). The phone: the pill's "device" setting (an id from `kdeconnect-cli -l`),
// else the first paired phone. Its status (reachable, battery) every 20 s through busctl; the SMS
// only while the card shows them. Nothing is kept: the conversations live on the phone.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call phone ring | status
Singleton {
    id: root

    readonly property string deviceSetting: Config.settingsOf("phone").device ?? ""    // the "device" setting (read here: the same without the pill)
    property string device: ""              // the one in use
    property string name: ""
    property bool reachable: false
    property int battery: -1
    property bool charging: false
    readonly property string path: "/modules/kdeconnect/devices/" + device
    readonly property string script: Quickshell.shellPath("pills/phone/scripts/phone.py")

    // ── status: which phone, reachable, battery (one small shell, every minute and on demand) ──
    function refresh() { if (!status.running) status.running = true }
    Process {
        id: status
        command: ["sh", "-c", `
            dev="$1"
            if [ -z "$dev" ]; then
                for d in $(busctl --user call org.kde.kdeconnect /modules/kdeconnect org.kde.kdeconnect.daemon devices bb false true 2>/dev/null | grep -o '"[A-Za-z0-9_]*"' | tr -d '"'); do
                    t=$(busctl --user get-property org.kde.kdeconnect /modules/kdeconnect/devices/$d org.kde.kdeconnect.device type 2>/dev/null)
                    case $t in *phone*) dev=$d; break ;; esac
                done
            fi
            [ -n "$dev" ] || exit 0
            p=/modules/kdeconnect/devices/$dev
            echo "dev $dev"
            busctl --user get-property org.kde.kdeconnect $p org.kde.kdeconnect.device name isReachable 2>/dev/null | sed 's/^/dev /'
            busctl --user get-property org.kde.kdeconnect $p/battery org.kde.kdeconnect.device.battery charge isCharging 2>/dev/null | sed 's/^/bat /'`,
            "sh", root.deviceSetting]
        stdout: StdioCollector {
            onStreamFinished: {
                const lines = text.split("\n").filter(l => l);
                const dev = lines.filter(l => l.startsWith("dev "));
                const bat = lines.filter(l => l.startsWith("bat "));
                root.device = dev.length ? dev[0].slice(4) : "";
                root.name = dev[1] ? (/^dev s "(.*)"$/.exec(dev[1])?.[1] ?? "") : "";
                root.reachable = dev[2] === "dev b true";
                root.battery = root.reachable && bat[0] ? parseInt(bat[0].replace(/^bat i /, "")) : -1;
                root.charging = root.reachable && bat[1] === "bat b true";
            }
        }
    }
    // every 20 s while a phone pill is seen (Seen.qml); unseen, only until a phone is found (Share
    // offers it to other pills: "phone.send"), and then every 5 minutes: none paired kept a busctl
    // going every 20 s for good
    Timer { interval: Seen.any("phone") ? 20000 : 300000; repeat: true; running: Seen.any("phone") || root.device === ""; triggeredOnStart: true; onTriggered: root.refresh() }
    // not reachable: ask KDE Connect to look for it on the network again (a broadcast), then check
    property bool searching: false
    function search() {
        searching = true;
        Quickshell.execDetached(["kdeconnect-cli", "--refresh"]);
        searchCheck.restart();
    }
    Timer { id: searchCheck; interval: 4000; onTriggered: { root.searching = false; root.refresh() } }
    onDeviceSettingChanged: refresh()

    // ── doing things (each a single D-Bus call) ──
    function dbus(obj, iface, method, sig, args) {
        if (!device) return;
        // ("--": what follows is never read as busctl's own options, whatever a shared text starts with)
        Quickshell.execDetached(["busctl", "--user", "call", "--", "org.kde.kdeconnect", path + obj, "org.kde.kdeconnect.device." + iface, method]
                                .concat(sig ? [sig].concat(args) : []));
    }
    function ring() { dbus("/findmyphone", "findmyphone", "ring", "", []) }
    function ping(text) { dbus("/ping", "ping", "sendPing", "s", [text]) }      // a notification on the phone
    function sendClipboard() { dbus("/clipboard", "clipboard", "sendClipboard", "", []) }
    // for every pill (elements/Share.qml): a place, a link, a text or an event to the phone, while it's reachable.
    // A place goes as its geo: link, which the phone opens in its map or navigation app.
    onReachableChanged: shareOffer()
    onDeviceChanged: shareOffer()
    function shareOffer() {
        if (!reachable || !device) { Share.drop("phone.send"); return }
        Share.accept("phone.send", { types: ["geo", "text/uri-list", "text/plain", "text/calendar", "notification", "picture"], label: () => Language.t("phone.phone"), icon: "phone",
            receive: p => {
                if (!root.reachable) return null;
                // pictures: the files, as KDE Connect shares them (the phone saves them)
                if (p.type === "picture") {
                    const files = Share.pictureFiles(p.data);
                    if (!files.length) return null;
                    root.sendFiles(files);
                    Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "phone", Language.t("phone.sent_to_the_phone"), Share.plain(p.label || files[0])]);
                    return "";
                }
                // a notification (the clock's alarm ringing): a ping on the phone, nothing on the bar
                if (p.type === "notification") { root.ping(String(p.data).slice(0, 500)); return "" }
                if (p.type === "text/plain") root.dbus("/share", "share", "shareText", "s", [p.data]);
                // an event as a .ics file: the phone's calendar app offers to add it
                else if (p.type === "text/calendar") {
                    if (!Share.readEvent(p.data)) return null;
                    Quickshell.execDetached(["python3", "-I", root.script, "event", root.device, String(p.data)]);
                }
                else {
                    // a place made anew from its numbers (and name), not passed on as it came; a link only if web
                    const where = p.type === "geo" ? Share.place(p.data) : null;
                    const url = p.type === "geo" ? (where ? Share.geo(where.lat, where.lon, where.label).data : "")
                                                 : String(p.data).split("\n")[0].trim();
                    if (!/^(geo:-?\d|https?:\/\/[^\s]+$)/i.test(url)) return null;     // (nothing else to open there)
                    root.dbus("/share", "share", "shareUrl", "s", [url]);
                }
                Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "phone", Language.t("phone.sent_to_the_phone"), Share.plain(p.label || p.data)]);
                return "";
            } });
    }
    function sendFiles(paths) {
        if (paths.length) dbus("/share", "share", "shareUrls", "as", [String(paths.length)].concat(paths.map(p => "file://" + p)));
    }

    // ── SMS (scripts/phone.py) ──
    property var threads: []                // the newest message of each conversation, newest first
    property bool threadsLoading: false
    property var thread: null               // { id, names, messages } open in the card
    property bool threadLoading: false
    property string smsError: ""
    function loadThreads() {
        if (!device || threadsProc.running) return;
        threadsLoading = true;
        threadsProc.running = true;
    }
    Process {
        id: threadsProc
        command: ["python3", "-I", root.script, "threads", root.device]
        stdout: StdioCollector {
            onStreamFinished: {
                root.threadsLoading = false;
                try {
                    const d = JSON.parse(text);
                    if (!d.ok) { root.smsError = d.error; return }
                    root.smsError = "";
                    root.threads = d.threads.slice(0, 60);
                } catch (e) { root.smsError = "bad data" }
            }
        }
    }
    // a thread opened while another is loading: that one is stopped, its answer dropped (elements/Ask.qml)
    property var asks: ({})
    function openThread(t) {
        thread = { id: t.thread, names: t.names, addresses: t.addresses, messages: [] };
        threadLoading = true;
        Qt.createComponent(Quickshell.shellPath("elements/Ask.qml")).createObject(root, {
            owner: root, kind: "thread", command: ["python3", "-I", script, "thread", device, String(t.thread), "40"],
            apply: text => {
                threadLoading = false;
                const d = JSON.parse(text);
                if (d.ok && thread && d.thread === thread.id) thread = Object.assign({}, thread, { messages: d.messages });
            },
            failed: () => { threadLoading = false } });
    }
    function closeThread() { thread = null; threadLoading = false; asks.thread?.drop() }
    // an answer, or a new message to a number; the thread is read again a little later
    function reply(text) {
        if (!thread || !text.trim()) return;
        sender.createObject(root, { command: ["python3", "-I", script, "reply", device, String(thread.id)], text: text }).running = true;
        afterSend.restart();
    }
    function send(number, text) {
        if (!number.trim() || !text.trim()) return;
        sender.createObject(root, { command: ["python3", "-I", script, "send", device, number], text: text }).running = true;
        afterSend.restart();
    }
    // phone.py reply / send, the text on its stdin (a command line anyone on the computer can read)
    Component {
        id: sender
        Process {
            property string text
            stdinEnabled: true
            onStarted: { write(text); stdinEnabled = false }      // (closed: the script reads to the end)
            onExited: destroy()
        }
    }
    Timer {
        id: afterSend
        interval: 2500
        onTriggered: { if (root.thread) root.openThread({ thread: root.thread.id, names: root.thread.names, addresses: root.thread.addresses }); root.loadThreads() }
    }
    function drop() { threads = []; closeThread() }

    IpcHandler {
        target: "phone"
        function ring(): void { root.ring() }
        function status(): string { root.refresh(); return root.device ? `${root.name}: ${root.reachable ? "reachable" : "away"}${root.battery >= 0 ? ", " + root.battery + " %" + (root.charging ? " charging" : "") : ""}` : "no phone" }
    }
}
