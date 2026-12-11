pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import qs.elements

// Mail for the bar: talks to scripts/mail.py (IMAP/SMTP, account from aerc's accounts.conf)
// over JSON lines. The password comes from KeePassXC (Secret Service), no prompt of its own.
// mail.py runs on its own and serves a Unix socket, so a bar reload just reconnects: the
// password and the IMAP connection stay, and KeePassXC isn't asked again. It quits by itself
// a minute after the last bar disconnects (its log: <state dir>/mail.log).
//   qs -p ~/.config/quickshell/ostrobar ipc call mail toggle    open/close the mail client
//   qs -p ~/.config/quickshell/ostrobar ipc call mail compose   write a new mail
//   qs -p ~/.config/quickshell/ostrobar ipc call mail fullscreen open it full screen (or back)
// Without the envelope on a bar (a background service, config.json "services"), new mail still comes as
// notifications; Open, toggle and compose go to the mail client of the "client" setting instead.
Singleton {
    id: root

    signal toggleRequested
    signal composeRequested(var draft)                 // draft: { subject, body } or null (an empty one)
    signal fullscreenRequested
    signal openRequested(string folder, string uid)    // e.g. "Open" on a new-mail notification
    signal changed(string folder)                      // something arrived / moved: refresh lists

    property string state: "starting"     // starting · unlocking · locked · ready · error · unset (no account)
    property string error: ""
    property string address: ""
    property bool gmail: false          // the account is Gmail: its search words (mail.py)
    property int unread: 0
    property var folders: []
    property var unreadList: []           // newest unread in the inbox (hover card)
    property var contacts: []             // [{addr, name}] most used first
    property string lastError: ""         // a failed action, shown in the client for a while

    readonly property bool ready: state === "ready"

    // ── requests ──
    property int nextId: 1
    property var pending: ({})
    function request(cmd, args, cb) {
        if (!sock.connected) { cb?.(false, root.hasAccount ? Language.t("mail.the_mail_process_isn_t_running") : Language.t("mail.mail_isn_t_set_up_yet", { py: "python3 ~/.config/quickshell/ostrobar/pills/mail/scripts/setup.py" })); return }
        const id = nextId++;
        if (cb) pending[id] = cb;
        send(Object.assign({ id: id, cmd: cmd }, args ?? {}));
    }
    function handle(line) {
        let m;
        try { m = JSON.parse(line) } catch (e) { return }
        if (m.id !== undefined) {
            const cb = pending[m.id];
            delete pending[m.id];
            if (!m.ok) { lastError = m.error; errorTimer.restart() }
            cb?.(m.ok, m.ok ? m.data : m.error);
            return;
        }
        switch (m.event) {
        case "status":
            state = m.state; error = m.error ?? ""; if (m.address) address = m.address; if (m.gmail !== undefined) gmail = m.gmail;
            if (state === "ready") { refreshFolders(); refreshUnread(); loadContacts() }
            break;
        case "unread":
            if (m.count !== unread) { unread = m.count; refreshUnread() }
            break;
        case "changed":
            refreshUnread(); refreshFolders(); changed(m.folder ?? "");
            break;
        case "open":
            if (viewed) openRequested(m.folder, String(m.uid));
            else openClient("");
            break;
        case "error":
            lastError = m.error; errorTimer.restart();
            break;
        }
    }
    Timer { id: errorTimer; interval: 8000; onTriggered: root.lastError = "" }

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    // senders whose pictures from the web always show (state dir, survives restarts)
    StateFile {
        id: prefsFile
        name: "mail.json"
        JsonAdapter { id: prefs; property var imageSenders: [] }
    }
    function trustsImages(addr) { return !!addr && prefs.imageSenders.includes(addr.toLowerCase()) }
    function trustImages(addr) {
        if (!addr || trustsImages(addr)) return;
        prefs.imageSenders = prefs.imageSenders.concat([addr.toLowerCase()]);
    }

    // (only when they differ: new arrays rebuild every row of the lists under the pointer)
    function same(a, b) { return JSON.stringify(a) === JSON.stringify(b) }
    function refreshFolders() { request("folders", {}, (ok, d) => { if (ok && !same(d.folders, root.folders)) root.folders = d.folders }) }
    // the newest unread, and the count (the backend's "unread" events don't reach a bar that
    // connected after them)
    function refreshUnread() { request("unread", { limit: 8 }, (ok, d) => { if (ok) { if (!same(d.messages, root.unreadList)) root.unreadList = d.messages; root.unread = d.total } }) }
    function loadContacts() { request("contacts", {}, (ok, d) => { if (ok) root.contacts = d.contacts }) }
    function unlock() { request("unlock", {}) }

    function send(obj) { sock.write(JSON.stringify(obj) + "\n"); sock.flush() }

    // ── the mail process: connect to it, start it if nothing is listening ──
    // in the runtime dir (yours only); without one, the state dir: /tmp would let another user
    // put a socket of their own there first and get what the bar sends
    readonly property string sockPath: Quickshell.env("XDG_RUNTIME_DIR") ? Quickshell.env("XDG_RUNTIME_DIR") + "/ostrobar-mail.sock"
                                                                        : Quickshell.statePath("mail.sock")
    function startDaemon() {
        Quickshell.execDetached(["python3", "-I", Quickshell.shellPath("pills/mail/scripts/mail.py"), "--socket", sockPath,
                                 "--lang", Language.lang, "--state", Quickshell.statePath("")]);
    }
    Socket {
        id: sock
        path: root.sockPath
        parser: SplitParser { onRead: line => root.handle(line) }
        onConnectedChanged: {
            if (connected) {
                root.tries = 0;
                root.send({ cmd: "_hello" });             // answers with the current status
                root.send({ cmd: "_lang", lang: Language.lang });
            } else {
                root.pending = ({});
                if (root.state === "ready") root.state = "starting";
                reconnect.restart();
            }
        }
        onError: if (root.hasAccount) reconnect.restart()
    }
    // no account in aerc's accounts.conf (a fresh install): nothing to start, no retrying; it starts
    // once there is one (the file is watched). Only the file, not the password: a KeePassXC still
    // locked at login isn't "not set up" (mail.py says "locked" for that)
    readonly property string accountsPath: (Quickshell.env("XDG_CONFIG_HOME") || Quickshell.env("HOME") + "/.config") + "/aerc/accounts.conf"
    property bool hasAccount: false
    FileView {
        path: root.accountsPath
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.hasAccount = /^\s*\[[^\]]+\]/m.test(text())
        onLoadFailed: root.hasAccount = false
    }
    onHasAccountChanged: {
        if (hasAccount) { state = "starting"; error = ""; tries = 0; sock.connected = true }
        else { reconnect.stop(); sock.connected = false; state = "unset"; error = "" }
    }
    // connecting again: 40 tries 0.5 s apart (mail.py started every 8th: it exits by itself if one
    // already runs), then, given up (the error shown), 1, 2, 4, 8 minutes, then every 10, each
    // starting it once: a mail.py that keeps dying costs a python every 10 minutes, not every 4 s.
    // Opening the card tries again at once (retry)
    readonly property int fastTries: 40
    property int tries: 0
    Timer {
        id: reconnect
        interval: root.tries < root.fastTries ? 500 : Math.min(600000, 60000 * Math.pow(2, root.tries - root.fastTries))
        onTriggered: {
            if (sock.connected || !root.hasAccount) return;
            if (root.tries >= root.fastTries || root.tries % 8 === 0) root.startDaemon();
            if (++root.tries >= root.fastTries) { root.state = "error"; root.error = Language.t("mail.the_mail_process_stopped", { socket: "socket" }) }
            sock.connected = false;
            sock.connected = true;
        }
    }
    function retry() {
        if (sock.connected || !hasAccount || tries < fastTries) return;
        tries = 0;
        reconnect.stop();
        reconnect.start();
    }
    Component.onCompleted: if (hasAccount) sock.connected = true; else state = "unset"
    Connections {
        target: Language
        function onLangChanged() { if (sock.connected) root.send({ cmd: "_lang", lang: Language.lang }) }
    }

    // ── small helpers shared by the widgets ──
    function who(a) { return a ? (a.name || a.addr || "") : "" }
    function when(ms, long) {
        if (!ms) return "";
        const d = new Date(ms), now = new Date();
        if (d.toDateString() === now.toDateString()) return DateTime.time(d.getTime());
        const days = (now - d) / 86400000;
        if (days < 6 && !long) return Language.locale.toString(d, "ddd " + DateTime.timeFormat());
        if (d.getFullYear() === now.getFullYear()) return Language.locale.toString(d, long ? "d MMM " + DateTime.timeFormat() : "d MMM");
        return Language.locale.toString(d, long ? "d MMM yyyy " + DateTime.timeFormat() : DateTime.dateFormat());
    }
    function size(b) { return b < 1024 ? b + " B" : b < 1048576 ? Math.round(b / 1024) + " kB" : (b / 1048576).toFixed(1) + " MB" }
    function folderIcon(role) {
        return ({ inbox: Theme.icon("folderInbox"), flagged: Theme.icon("folderStarred"), important: Theme.icon("folderImportant"), sent: Theme.icon("folderSent"),
                  drafts: Theme.icon("folderDrafts"), all: Theme.icon("folderAll"), junk: Theme.icon("folderJunk"), trash: Theme.icon("folderTrash") })[role] ?? Theme.icon("folder");
    }

    // ── the envelope on a bar, or the mail client ──
    // the envelope shows the mail itself while it's on a bar; without it, the "client" setting does:
    // "aerc" (in a terminal), "thunderbird", or a command that takes a mailto: link as its last argument
    readonly property bool viewed: Config.onBar("mail")
    readonly property string client: String(Config.settingsOf("mail").client ?? "aerc").trim() || "aerc"
    function toggle() { if (viewed) toggleRequested(); else openClient("") }
    // a new mail, with a subject and text already in it (or none)
    function compose(draft) {
        if (viewed) composeRequested(draft ?? null);
        else openClient(mailto(draft));
    }
    function mailto(d) {
        const q = [d?.subject ? "subject=" + encodeURIComponent(d.subject) : "", d?.body ? "body=" + encodeURIComponent(d.body) : ""].filter(x => x);
        return "mailto:" + (q.length ? "?" + q.join("&") : "");
    }
    // the client's window, if one is open: brought forward instead of starting another
    function clientWindow() {
        const ids = client === "aerc" ? ["ostrobar-mail"]
                  : client === "thunderbird" ? ["thunderbird", "org.mozilla.thunderbird", "net.thunderbird.thunderbird"]
                  : [client.split(/\s+/)[0].split("/").pop().toLowerCase()];
        return ToplevelManager.toplevels.values.find(t => ids.includes(String(t.appId).toLowerCase())) ?? null;
    }
    function openClient(link) {
        const open = clientWindow();
        if (open && !link) { open.activate(); return }
        Quickshell.execDetached(client === "aerc"
            ? (link && open ? ["aerc", link]        // (a running aerc takes the link and opens it itself)
                            : [Quickshell.shellPath("elements/scripts/terminal.sh"), "--class", "ostrobar-mail", "--title", Language.t("mail.mail"), "--", "aerc"].concat(link ? [link] : []))
            : client.split(/\s+/).concat(link ? [link] : []));
    }

    IpcHandler {
        target: "mail"
        function toggle(): void { root.toggle() }
        function compose(): void { root.compose(null) }
        function fullscreen(): void { if (root.viewed) root.fullscreenRequested(); else root.openClient("") }
        function unlock(): void { root.unlock() }
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    // its own new-mail notifications (mail.py's, desktop entry "ostrobar-mail"): the envelope shows them,
    // so the bell leaves them out while it's on a bar (an extra: config "extras": { "mail.notices": true })
    QtObject { Component.onCompleted: Share.accept("mail.notices", { types: [], label: () => Language.t("mail.mail"), icon: "mail", view: true,
                                                                     claims: note => note.entry === "ostrobar-mail" }) }
    // "Send to → Mail": a new mail with it (a place, a link, text, an event) as its text; in the envelope's
    // own mail while it's on a bar, else in the client (an extra: config "extras": { "mail.compose": true })
    QtObject { Component.onCompleted: Share.accept("mail.compose", { types: ["geo", "text/plain", "text/uri-list", "text/calendar"], label: () => Language.t("mail.mail"), icon: "mail",
                                                                     receive: p => { const t = Share.asText(p); if (!t) return null; root.compose({ subject: t.title, body: t.text }); return "" } }) }
    // forgotten by mail.py while it runs (what it holds in memory too), and the files by the bar either way:
    // the addresses it learned and the pictures it kept (mail.py's contacts_path, IMG_CACHE)
    QtObject { Component.onCompleted: Privacy.keeps("mail", () => Language.t("mail.the_addresses_learned_from_your_mail"), () => {
        root.request("forget", {}, () => root.loadContacts());
        root.contacts = [];
        const cache = (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar-mail";
        Quickshell.execDetached(["sh", "-c", 'rm -f "$1"; rm -rf "$2"', "forget", Quickshell.statePath("mail-contacts.json"), cache]);
    }) }

}
