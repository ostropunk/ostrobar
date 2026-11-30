pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import Quickshell.Services.Notifications
import qs.elements

// The bar's own notification daemon (replaces swaync). Owns org.freedesktop.Notifications,
// keeps every notification until it's dismissed (the history in the bell card), and keeps
// a short list of "popups" that show as cards under the bell on the focused monitor.
// The history survives restarts (notif-history.json in the state folder), see "history" below.
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs toggle   open/close the card
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs dnd      toggle do-not-disturb
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs clear    dismiss everything
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs open     open the newest (focus the app that sent it)
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs reply    quick reply to the newest one that allows it
Singleton {
    id: root

    signal openRequested

    // ── do not disturb (survives restarts) ──
    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {
        id: file
        name: "notifs.json"
        JsonAdapter { id: cfg; property bool dnd: false }
    }
    readonly property bool dnd: cfg.dnd
    function toggleDnd() { setDnd(!cfg.dnd) }
    function setDnd(on) { cfg.dnd = on; if (on) popups = [] }

    // ── arrival times (Notification has no timestamp of its own) ──
    property var times: ({})
    function timeOf(n) { return n?.restored ? n.time : times[n?.id] ?? Date.now() }

    // ── history across restarts ──
    // The live notifications end with the process. What they said is saved (a snapshot whenever the
    // list changes) and shown again after a restart as plain entries: no buttons or reply box, since
    // the app that sent them is gone, but a click still focuses the app and dismissing works as usual.
    // After a hot reload the live ones are still there: they get their saved arrival times back
    // instead of turning into duplicates.
    property var restored: []
    FileView {
        id: historyFile
        path: Quickshell.statePath("notif-history.json")
        blockLoading: true
        printErrors: false      // no file yet is fine
    }
    Component.onCompleted: {
        restoreHistory();
        // for the rules (elements/Rules.qml): do not disturb by the clock
        Hooks.provide("notifs.setDnd", on => root.setDnd(on));
    }
    function restoreHistory() {
        let saved = [];
        try { saved = JSON.parse(historyFile.text() || "[]") } catch (e) { console.warn("notif-history.json:", e) }
        if (!Array.isArray(saved)) saved = [];
        const live = server.trackedNotifications.values;
        const t = Object.assign({}, times), back = [];
        saved.forEach((s, i) => {
            const n = live.find(n => n.id === s.liveId && n.summary === s.summary);
            if (n) t[n.id] = s.time;
            else back.push(Object.assign({}, s, { id: "saved-" + i, liveId: -1, restored: true, actions: [], hints: {},
                                                  hasInlineReply: false, resident: false, transient: false, expireTimeout: 0 }));
        });
        times = t;
        restored = back;
    }
    function snapshot(n) {
        if (n.restored) return { liveId: -1, time: n.time, appName: n.appName, desktopEntry: n.desktopEntry,
                                 appIcon: n.appIcon, image: n.image, summary: n.summary, body: n.body, urgency: n.urgency };
        const im = n.image ?? "";
        return { liveId: n.id, time: timeOf(n), appName: n.appName ?? "", desktopEntry: n.desktopEntry ?? "",
                 appIcon: n.appIcon ?? "", image: im.startsWith("image://qsimage") ? "" : im,   // in-memory: gone after a restart
                 summary: n.summary ?? "", body: n.body ?? "", urgency: n.urgency };
    }
    readonly property int historyMax: 100
    function saveHistory() { historyFile.setText(JSON.stringify(list.slice(0, historyMax).map(snapshot), null, 1)) }
    Timer { id: saveSoon; interval: 500; onTriggered: root.saveHistory() }
    onListChanged: saveSoon.restart()

    NotificationServer {
        id: server
        keepOnReload: true
        persistenceSupported: true
        bodySupported: true
        bodyMarkupSupported: true
        bodyHyperlinksSupported: true
        bodyImagesSupported: false
        actionsSupported: true
        imageSupported: true
        inlineReplySupported: true     // KDE Connect (SMS), Telegram… reply right in the card

        onNotification: n => {
            n.tracked = true;
            // the sender's process chain from its "sender-pid" hint (libnotify: notify-send, GTK apps,
            // Electron), read now: the sender waits for this reply, and a notify-send is gone by the
            // time someone clicks. Senders without the hint (kitty) come from the watcher below.
            const hinted = +(n.hints?.["sender-pid"] ?? 0);
            if (hinted > 1) root.setSender(n.id, root.pidChain(hinted));
            // one line per notification in `qs -p … log` — handy when an app needs special handling.
            // Never what it says (summary, body): the log ends up in bug reports
            console.info("notif:", JSON.stringify({ app: n.appName, entry: n.desktopEntry, icon: n.appIcon,
                urgency: n.urgency, resident: n.resident,
                reply: n.hasInlineReply, actions: n.actions.map(a => a.identifier + "=" + a.text), hints: n.hints,
                sender: root.senders[n.id] ?? [] }));
            const t = Object.assign({}, root.times); t[n.id] = Date.now(); root.times = t;
            n.closed.connect(() => { root.unpop(n); if (root.replying === n) root.replying = null });
            if (!root.dnd || n.urgency === NotificationUrgency.Critical) root.pop(n);
        }
    }

    // newest first: the live ones and those restored from before a restart
    readonly property var list: server.trackedNotifications.values.concat(restored).sort((a, b) => timeOf(b) - timeOf(a))
    readonly property int count: list.length

    // ── popups ──
    property var popups: []
    property var replying: null        // the notification whose reply box is open (needs the keyboard)
    property string popupScreen: ""     // the monitor that was focused when the latest one arrived
    signal arrived(var n)       // a popup came (the bell on popupScreen says it to a screen reader)
    function pop(n) {
        popupScreen = Hyprland.focusedMonitor?.name ?? "";
        popups = [n].concat(popups.filter(p => p !== n)).slice(0, 4);   // replaced → back on top
        arrived(n);
    }
    function unpop(n) {
        if (!popups.includes(n)) return;
        popups = popups.filter(p => p !== n);
        if (n.transient) n.expire();     // transient ones never go into the history
    }

    // ── who sent what ──
    // id → [pid, parent pid, …] of the sending process, so a click can focus *that* window:
    // the kitty window Claude runs in rather than any kitty, the Signal window on special:signal…
    // From the "sender-pid" hint (above) or, for senders without one, scripts/notif-watch.awk, which
    // follows the bus (a few MB) and asks who's behind the sender's bus name.
    readonly property string helper: Quickshell.shellPath("pills/notification/scripts/notif-helper.py")
    property var senders: ({})
    function setSender(id, pids) {
        if (!pids.length || root.senders[id]?.length) return;
        const s = Object.assign({}, root.senders); s[id] = pids; root.senders = s;
    }
    Process {
        running: true
        command: ["awk", "-f", Quickshell.shellPath("pills/notification/scripts/notif-watch.awk")]
        stdout: SplitParser {
            onRead: line => { const [id, ...pids] = line.trim().split(" "); root.setSender(id, pids) }
        }
    }
    // a pid and its parents, from /proc/<pid>/stat (the parent comes after the name in parentheses)
    FileView { id: procStat; blockLoading: true; printErrors: false }
    function pidChain(pid) {
        const out = [];
        while (pid > 1 && out.length < 32) {
            out.push(String(pid));
            procStat.path = `/proc/${pid}/stat`;
            procStat.reload();          // the same reader for every file: read this one now
            procStat.waitForJob();
            const m = /\)\s+\S+\s+(\d+)/.exec(procStat.text());
            pid = m ? +m[1] : 0;
        }
        return out;
    }
    function appKey(n) { return (n.desktopEntry || n.appName || "").toLowerCase() }
    // the sender's pids, the process itself first, then its parents
    function senderPids(n) {
        const p = (senders[n.id] ?? []).slice();
        const h = n.hints?.["sender-pid"];
        if (h && !p.includes(String(h))) p.push(String(h));
        return p;
    }
    function focusSender(n) {
        Quickshell.execDetached(["python3", "-I", helper, "focus", appKey(n)].concat(senderPids(n)));
    }

    // ── per-app behaviour ──
    // pasteReply: the app has no inline reply of its own (Signal on Linux), so a quick reply opens
    // the conversation through the default action and pastes the text there (notif-helper.py reply)
    readonly property var profiles: ({
        "signal": { pasteReply: true },
        "signal-desktop": { pasteReply: true }
    })
    function profile(n) { return profiles[appKey(n)] ?? profiles[(n.appName ?? "").toLowerCase()] ?? {} }
    function defaultAction(n) { return n.actions.find(a => a.identifier === "default") ?? null }
    function canReply(n) { return n.hasInlineReply || (profile(n).pasteReply === true && defaultAction(n) !== null) }

    // ── actions ──
    function done(n) { if (!n.resident) dismiss(n); else unpop(n) }
    function dismiss(n) {
        unpop(n);
        if (n.restored) restored = restored.filter(r => r !== n);
        else n.dismiss();
    }
    function clearAll() { popups = []; list.slice().forEach(n => { if (!n.resident) dismiss(n) }) }
    // click on a card / "Open": the app's default action (Signal opens the conversation)
    // and focus on the sending window (Hyprland shows its special workspace by itself)
    function activate(n) {
        defaultAction(n)?.invoke();
        focusSender(n);
        done(n);
    }
    // the app's own buttons ("Mark as read"…) — no focus change
    function invoke(n, action) {
        action.invoke();
        done(n);
    }
    function reply(n, text) {
        if (text.trim() === "") return;
        if (n.hasInlineReply) n.sendInlineReply(text);
        else {
            defaultAction(n)?.invoke();
            Quickshell.execDetached(["python3", "-I", helper, "reply", appKey(n), text].concat(senderPids(n)));
        }
        done(n);
    }

    // the notification's own picture (avatar, cover…) — a themed-icon "image" that doesn't
    // exist gives "" instead of Qt's missing-image checkerboard
    function imageFor(n) {
        const im = n?.image ?? "";
        if (im.startsWith("image://icon/")) return Quickshell.iconPath(im.slice(13), true);
        return im;
    }
    // icon for a card: the app icon
    function iconFor(n) {
        const ic = n.appIcon || DesktopEntries.byId(n.desktopEntry)?.icon || "";
        if (ic === "") return "";
        if (ic.startsWith("/")) return "file://" + ic;
        if (ic.includes("://")) return ic;
        return Quickshell.iconPath(ic, true);
    }

    IpcHandler {
        target: "notifs"
        function toggle(): void { root.openRequested() }
        function dnd(): void { root.toggleDnd() }
        function clear(): void { root.clearAll() }
        function open(): void { if (root.list.length > 0) root.activate(root.list[0]) }
        // quick reply to the newest notification that can take one (open the card if it isn't popping up)
        function reply(): void {
            const n = root.list.find(x => root.canReply(x));
            if (!n) return;
            if (!(root.popups.includes(n) && !root.dnd)) root.openRequested();
            root.replying = n;
        }
    }
}
