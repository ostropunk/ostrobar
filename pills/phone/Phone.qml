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
    // the status script's lines ("dev ID", "name s \"Pixel\"", "isReachable b true", "charge i 80",
    // "isCharging b false"), by their names: tests/phonestatus_test.js
    function parseStatus(text) {
        const kv = {};
        for (const l of text.split("\n")) { const i = l.indexOf(" "); if (i > 0) kv[l.slice(0, i)] = l.slice(i + 1) }
        const reachable = kv.isReachable === "b true";
        const charge = /^i (-?\d+)$/.exec(kv.charge ?? "");
        return { device: kv.dev ?? "", name: /^s "(.*)"$/.exec(kv.name ?? "")?.[1] ?? "", reachable: reachable,
                 battery: reachable && charge ? parseInt(charge[1]) : -1, charging: reachable && kv.isCharging === "b true" };
    }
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
            # one property a call, each line named: a property that fails is left out, not the next read as it
            for q in name isReachable; do
                v=$(busctl --user get-property org.kde.kdeconnect $p org.kde.kdeconnect.device $q 2>/dev/null) && echo "$q $v"
            done
            for q in charge isCharging; do
                v=$(busctl --user get-property org.kde.kdeconnect $p/battery org.kde.kdeconnect.device.battery $q 2>/dev/null) && echo "$q $v"
            done`,
            "sh", root.deviceSetting]
        stdout: StdioCollector {
            onStreamFinished: {
                const s = root.parseStatus(text);
                root.device = s.device; root.name = s.name; root.reachable = s.reachable;
                root.battery = s.battery; root.charging = s.charging;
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
    // an answer, or a new message to a number; the thread is read again once the phone tells of it
    function reply(text) {
        if (!thread || !text.trim()) return;
        sender.createObject(root, { command: ["python3", "-I", script, "reply", device, String(thread.id)], text: text,
                                    draft: String(thread.id), who: thread.names.join(", ") }).running = true;
    }
    function send(number, text) {
        if (!number.trim() || !text.trim()) return;
        sender.createObject(root, { command: ["python3", "-I", script, "send", device, number], text: text,
                                    draft: "new", who: number }).running = true;
    }
    // what was written and isn't sent: a conversation's id, or "new" → { text, number }. A message that
    // couldn't be sent, and an answer begun before another conversation was opened
    property var drafts: ({})
    function keepDraft(key, draft) {
        const all = Object.assign({}, drafts);
        if (draft && draft.text) all[key] = draft; else delete all[key];
        drafts = all;
    }
    function takeDraft(key) { const d = drafts[key] ?? null; if (d) keepDraft(key, null); return d }
    // phone.py reply / send, the text on its stdin (a command line anyone on the computer can read)
    Component {
        id: sender
        Process {
            id: sending
            property string text
            property string draft           // whose it is, if it can't be sent (drafts)
            property string who
            stdinEnabled: true
            onStarted: { write(text); stdinEnabled = false }      // (closed: the script reads to the end)
            stdout: StdioCollector { id: answer }
            onExited: {
                let d = {};
                try { d = JSON.parse(answer.text) } catch (e) {}
                root.sent(sending, d.ok === true, d.error ?? "");
                destroy();
            }
        }
    }
    function sent(p, ok, error) {
        if (!ok) {
            console.warn("phone: message not sent:", error || "no answer");
            keepDraft(p.draft, { text: p.text, number: p.draft === "new" ? p.who : "" });
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "phone", "--", Language.t("phone.the_message_wasn_t_sent"),
                                     Language.t("phone.not_sent_kept", { who: Share.plain(p.who), error: Share.plain(error || "KDE Connect") })]);
            return;
        }
        if (thread) openThread({ thread: thread.id, names: thread.names, addresses: thread.addresses });
        loadThreads();
    }
    function drop() { threads = []; closeThread() }

    IpcHandler {
        target: "phone"
        function ring(): void { root.ring() }
        function status(): string { root.refresh(); return root.device ? `${root.name}: ${root.reachable ? "reachable" : "away"}${root.battery >= 0 ? `, ${root.battery}%${root.charging ? " charging" : ""}` : ""}` : "no phone" }
    }
}
