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
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs dnd      do-not-disturb on ⇄ off; says which ("on" / "off")
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs setDnd true|false   on or off, whatever it was; says which
//   qs -p ~/.config/quickshell/ostrobar ipc call notifs dndState "on" / "off", changing nothing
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
    function setDnd(on) { cfg.dnd = on; if (on) { popups = []; queue = []; extra = 0 } }

    // ── streams: groups of popups, each with its own place on the screen and its own say in what
    // screen captures show (the pill's "streams" setting). The first that matches a notification takes
    // it: "apps" (patterns, as a mode's: desktop entry or app name) and "urgency" ("low", "normal",
    // "critical"), either left out: any. One with neither catches the rest (made, at the bell, if
    // none does). "where": "bell" (under the bell; the default) or { "screen": "focused" or a monitor's
    // name, "corner": "top-right" …, "x", "y" (px from that corner) }. "captured": recordings,
    // screenshots and screen sharing show it (default: config "captures": "noNotifications"; under
    // the bell, one window shows them all: seen if one of them says so). "overlay": over full-screen windows (default: as the mode's bar) ──
    readonly property var streams: parseStreams(settings.streams)
    function parseStreams(raw) {
        const out = [];
        for (const s of (Array.isArray(raw) ? raw : [])) {
            if (!s || typeof s !== "object" || !s.name) { console.warn(`notifications: a stream needs a "name"`); continue }
            const name = String(s.name).toLowerCase().replace(/[^a-z0-9-]/g, "-");
            if (out.some(o => o.name === name)) { console.warn(`notifications: two streams named "${name}"`); continue }
            out.push({ name: name, apps: patterns(s.apps), urgency: Array.isArray(s.urgency) ? s.urgency.map(u => String(u).toLowerCase()) : null,
                       captured: typeof s.captured === "boolean" ? s.captured : null,
                       overlay: typeof s.overlay === "boolean" ? s.overlay : null,
                       where: s.where && typeof s.where === "object" && !Array.isArray(s.where) ? s.where : "bell" });
        }
        if (!out.some(o => o.apps === null && o.urgency === null))
            out.push({ name: "rest", apps: null, urgency: null, captured: null, overlay: null, where: "bell" });
        return out;
    }
    function urgencyWord(n) { return n.urgency === NotificationUrgency.Critical ? "critical" : n.urgency === NotificationUrgency.Low ? "low" : "normal" }
    function streamOf(n) { return pickStream(streams, n, urgencyWord(n)) }
    function pickStream(list, n, urgency) {
        return (list.find(s => (s.apps === null || allowed(s.apps, n)) && (s.urgency === null || s.urgency.includes(urgency))) ?? list[list.length - 1]).name;
    }
    function stream(name) { return streams.find(s => s.name === name) ?? null }
    // the stream a popup came in (kept: a change to "streams" doesn't move the ones showing)
    property var streamFor: ({})
    function streamOfShown(n) { return streamFor[n.id] ?? streamOf(n) }
    // at the bell: its "where" says so and a bell is on the bar of the monitor the popups go to (else
    // in that screen's top-right corner). The bells there are now (each pill adds itself: a mode's
    // bar or a monitor's own rows can have none)
    property var bells: []
    function addBell(b) { if (!bells.includes(b)) bells = bells.concat([b]) }
    function removeBell(b) { bells = bells.filter(x => x !== b) }
    readonly property bool bellThere: bells.some(b => b.screenName === popupScreen)
    function atBell(name) { return bellThere && (stream(name)?.where ?? "bell") === "bell" }
    // where a stream away from the bell goes: { screen, corner, x, y }
    function placeOf(name) {
        const w = stream(name)?.where;
        const o = w && typeof w === "object" ? w : {};
        const corner = ["top-left", "top-right", "bottom-left", "bottom-right"].includes(o.corner) ? o.corner : "top-right";
        return { screen: typeof o.screen === "string" && o.screen ? o.screen : "focused", corner: corner,
                 x: Number(o.x) >= 0 ? Number(o.x) : Theme.px(12), y: Number(o.y) >= 0 ? Number(o.y) : Theme.px(12) };
    }
    // seen by screen captures: its own "captured", else the notifications' (config "captures")
    function capturedOf(name) { const c = stream(name)?.captured; return typeof c === "boolean" ? c : Config.captureNotifications }
    readonly property var bellPopups: popups.filter(n => atBell(streamOfShown(n)))
    readonly property var placedPopups: popups.filter(n => !atBell(streamOfShown(n)))
    // the streams away from the bell, each its own window (NotifStreams.qml), their capture rules set
    readonly property var placedStreams: streams.filter(s => !atBell(s.name)).map(s => s.name)
    onPlacedStreamsChanged: tellCaptures()
    onStreamsChanged: tellCaptures()
    Connections { target: Config; function onCaptureNotificationsChanged() { root.tellCaptures() } }
    function tellCaptures() {
        const want = {};
        for (const name of placedStreams) want["ostrobar-popups-" + name] = capturedOf(name);
        Captures.setLayers("notification", want);
        // the bell's popups: as its streams say, when one says ("captured" on a stream at the bell)
        const said = streams.filter(s => s.where === "bell" && typeof s.captured === "boolean");
        Captures.setBell(said.length ? said.some(s => s.captured) : null);
    }
    LazyLoader {
        active: root.placedPopups.length > 0
        source: Quickshell.shellPath("pills/notification/NotifStreams.qml")
    }
    readonly property string cardPath: Quickshell.shellPath("pills/notification/NotifCard.qml")
    SystemClock { id: clock; precision: SystemClock.Minutes }
    // when it came, in words: "now", "5 min", "14:02", "3 Dec 14:02"
    function ago(n) {
        const t = timeOf(n), mins = Math.floor((clock.date.getTime() - t) / 60000);
        if (mins < 1) return Language.t("notification.now");
        if (mins < 60) return Language.t("notification.min", { mins: mins });
        const d = new Date(t);
        return Language.locale.toString(d, new Date().toDateString() === d.toDateString() ? DateTime.timeFormat() : "d MMM " + DateTime.timeFormat());
    }

    // ── the notification pill's settings (NotificationConfig.json) ──
    // its settings, read here (the same without the pill on the bar: config.json "services")
    readonly property var settings: Config.settingsOf("notification")
    readonly property real popupSeconds: Math.max(1, settings.popupSeconds ?? 6)    // how long a popup stays before the next waiting one comes
    readonly property bool announce: settings.announce !== false                     // a new popup said to a screen reader

    // ── a mode's notifications (config "modes": { "game": { "notifications": { … } } }, Modes.qml) ──
    // "popups": the apps that pop up while it's on, "bell": the apps that show in the bell's list
    // (patterns, as the mode's "apps": desktop entry or app name; [] none; left out: all), "critical":
    // critical ones come through whatever the lists say (true unless false). What the bell leaves
    // out is held (a dot on the bell); what didn't pop up comes back when the mode ends: into the
    // bell, the newest as popups, the rest as "+N" on their stack's edge.
    readonly property var modeRules: { const r = Modes.mode?.notifications; return r && typeof r === "object" && !Array.isArray(r) ? r : null }
    function patterns(list) {
        if (!Array.isArray(list)) return null;           // left out: every app
        const out = [];
        for (const p of list) { try { out.push(new RegExp(String(p), "i")) } catch (e) { console.warn(`notifications: "${p}" isn't a pattern`) } }
        return out;
    }
    readonly property var popupApps: modeRules ? patterns(modeRules.popups) : null
    // the streams that pop up while it's on ("streams": names; left out: all)
    readonly property var popupStreams: modeRules && Array.isArray(modeRules.streams) ? modeRules.streams.map(x => String(x).toLowerCase()) : null
    readonly property var bellApps: modeRules ? patterns(modeRules.bell) : null
    readonly property bool criticalThrough: modeRules?.critical !== false
    function allowed(apps, n) { return apps === null || apps.some(re => re.test(n.desktopEntry ?? "") || re.test(n.appName ?? "")) }
    property var held: []               // out of the bell until the mode ends
    property var missed: []             // didn't pop up while it was on (the held ones too)
    readonly property int heldCount: held.length
    property string heldMode: ""        // the mode they came in
    signal released(int count, string mode)     // the mode ended with these (said to a screen reader)
    // the mode ended (or another began): what it kept back comes back
    Connections {
        target: Modes
        function onActiveChanged() { root.release() }
    }
    function release() {
        const back = missed.slice().sort((a, b) => timeOf(b) - timeOf(a));
        held = []; missed = [];
        if (!back.length) return;
        released(back.length, heldMode);
        if (dnd) return;
        popupScreen = Hyprland.focusedMonitor?.name ?? "";
        // the newest of each stream, as many as it has room for (4 a stream); the rest "+N" at the bell
        const shown = [], room = {};
        for (const n of back.filter(x => !popups.includes(x))) {
            const st = streamOf(n);
            if (room[st] === undefined) room[st] = Math.max(0, 4 - popups.filter(p => streamOfShown(p) === st).length);
            if (room[st] > 0) { room[st]--; shown.push(n) }
        }
        const f = Object.assign({}, streamFor);
        for (const n of shown) f[n.id] = streamOf(n);
        streamFor = f;
        popups = shown.concat(popups);
        extra = back.length - shown.length;    // in the bell: "+N" on the stack's edge until these go
    }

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
        // do not disturb from whoever sends it (the automations, by the clock: elements/Automations.qml)
        Share.accept("notification.dnd", { types: ["do-not-disturb"], label: () => Language.t("notification.notifications"), icon: "bell",
            receive: p => {
                if (p.data !== "on" && p.data !== "off") return null;
                root.setDnd(p.data === "on");
                return p.data === "on" ? Language.t("notification.do_not_disturb_2") : "";
            } });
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
    // (not those folded into another: the same news once)
    function saveHistory() { historyFile.setText(JSON.stringify(all.filter(n => !foldedInto[n.id] && !forgotten[n.id]).slice(0, historyMax).map(snapshot), null, 1)) }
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
            n.closed.connect(() => {
                root.unpop(n);
                if (root.replying === n) root.replying = null;
                if (root.held.includes(n)) root.held = root.held.filter(h => h !== n);
                if (root.missed.includes(n)) root.missed = root.missed.filter(h => h !== n);
            });
            const critical = n.urgency === NotificationUrgency.Critical;
            // a mode that keeps some back: held out of the bell, or just not popped up
            // the same news as one already here (the phone's mail app and the bar's mail): one
            // notification, the other folded into it: no popup, not in the bell, its app named on it
            const twin = root.twinOf(n);
            if (twin) {
                const f = Object.assign({}, root.foldedInto); f[n.id] = twin.id; root.foldedInto = f;
                const a = Object.assign({}, root.alsoFrom); a[twin.id] = (a[twin.id] ?? []).concat([n.appName || "?"]); root.alsoFrom = a;
                return;
            }
            if (root.modeRules && !(critical && root.criticalThrough)) {
                root.heldMode = Modes.active;
                if (!root.allowed(root.bellApps, n)) { root.held = root.held.concat([n]); root.missed = root.missed.concat([n]); return }
                if (!root.allowed(root.popupApps, n)
                    || root.popupStreams && !root.popupStreams.includes(root.streamOf(n))) { root.missed = root.missed.concat([n]); return }
            }
            if (!root.dnd || critical) root.pop(n);
        }
    }

    // ── another notification daemon (dunst, mako, swaync …) ──
    // Only one program gets the notifications. Another one that had them when the bar started (or that
    // D-Bus started in the moment the bar restarted: dunst and mako start when a notification comes
    // and nobody takes it) gets them all, the bell none, for as long as it runs. The bell says
    // so, and a notification once (it goes to that program): uninstall it, or take this pill off.
    // Checked at the start, then every 30 s while another has them. The bar waits in D-Bus's queue
    // for the name: when the other one goes, it has them at once (seen in the VM), and the warning
    // goes at the next check.
    property string otherDaemon: ""     // its program name; "": the bar has them
    Process {
        id: ownerCheck
        command: ["sh", "-c", 'o=$(busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus '
                  + 'GetConnectionUnixProcessID s org.freedesktop.Notifications 2>/dev/null | cut -d" " -f2); '
                  + '[ -z "$o" ] || [ "$o" = "$1" ] && exit; cat /proc/$o/comm 2>/dev/null || echo "?"',
                  "sh", String(Quickshell.processId)]
        stdout: StdioCollector {
            onStreamFinished: {
                const name = text.trim();
                if (name && !root.otherDaemon) {
                    console.warn(`notifications: ${name} gets them, the bell none (only one program can)`);
                    told.command = ["notify-send", "-a", "ostrobar", "-p", "-i", "dialog-warning",
                        "-A", "off=" + Language.t("notification.take_the_pill_off"),
                        Language.t("notification.the_bell_gets_none"), Language.t("notification.other_daemon", { name: name })];
                    told.running = true;
                }
                root.otherDaemon = name;
            }
        }
    }
    Timer { running: true; interval: 5000; onTriggered: ownerCheck.running = true }
    Timer { running: root.otherDaemon !== ""; interval: 30000; repeat: true; onTriggered: ownerCheck.running = true }
    Process {
        id: told
        stdout: SplitParser { onRead: line => { if (line.trim() === "off") root.takePillOff() } }
    }
    // keep the other program: this pill off the bar and out of the background services
    function takePillOff() { Installs.change(["--pills-remove", "notification"]) }

    // ── shown elsewhere, or twice ──
    // A pill on the bar that shows some notifications itself (the mail pill its new mail: a Share
    // receiver's "claims", an extra such as "mail.notices") takes them out of the bell's list; their
    // popup still comes, once. The same news from two apps within 10 minutes (the same sender line and
    // subject: the phone's mail app and the bar's mail) is one notification: the second is folded
    // into the first (no popup, not in the list; the first names its app and takes it along when
    // dismissed).
    function plainText(t) {
        return String(t ?? "").replace(/<[^>]*>/g, "").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"")
            .replace(/&#39;|&apos;/g, "'").replace(/&amp;/g, "&")
            .replace(/[‎‏‪-‮⁦-⁩]/g, "")     // direction marks (a phone's "⁨Anna⁩: …")
            .replace(/[ \t]+/g, " ").replace(/ *\n */g, "\n").trim();
    }
    function noteOf(n) { return { app: n.appName ?? "", entry: n.desktopEntry ?? "", summary: plainText(n.summary), body: plainText(n.body) } }
    function claimed(n) { return Share.claimedBy(noteOf(n)) !== "" }
    property var foldedInto: ({})       // id → the id of the one it was folded into
    property var alsoFrom: ({})         // id → the apps whose same news was folded into it
    // what makes two the same news: the title (the sender) and the text's first line, in lower case,
    // and also the title without an app's "Gmail: " in front (a phone's mirrored notifications), and a
    // phone's message mirrored with the app as its title (KDE Connect: "Signal", then "Anna: …" in the
    // text, a conversation's earlier messages first and the newest last): the sender with the first and
    // with the last message
    function newsKeys(summary, body) {
        const lines = String(body ?? "").toLowerCase().split(/\n/).map(l => l.trim()).filter(l => l);
        const t = String(summary ?? "").trim().toLowerCase();
        if (!t || !lines.length) return [];
        const keys = [t + "\n" + lines[0]], m = /^[^:]{1,30}:\s*(.+)$/.exec(t);
        if (m) keys.push(m[1] + "\n" + lines[0]);
        const s = /^([^:]{1,40}):\s*(.*)$/.exec(lines[0]);
        if (s) {
            const said = [s[2].trim()].concat(lines.slice(1)).filter(l => l);
            if (said.length) keys.push(s[1].trim() + "\n" + said[0], s[1].trim() + "\n" + said[said.length - 1]);
        }
        return keys;
    }
    function sameNews(a, b) { const kb = newsKeys(b.summary, b.body); return newsKeys(a.summary, a.body).some(k => kb.includes(k)) }
    function twinOf(n) {
        const me = noteOf(n), now = Date.now();
        return all.find(o => o !== n && o.id !== n.id && !foldedInto[o.id] && now - timeOf(o) < 600000 && sameNews(noteOf(o), me)) ?? null;
    }

    // newest first: the live ones and those restored from before a restart
    readonly property var all: server.trackedNotifications.values.concat(restored).sort((a, b) => timeOf(b) - timeOf(a))

    // ── the maps by id (times, streamFor, senders, foldedInto, alsoFrom, forgotten) lose the ones
    // that are gone: they only grew, each copied whole at every arrival ──
    property int lastId: 0                  // the newest id seen: one above it hasn't come yet (its sender's pids can come first)
    onAllChanged: Qt.callLater(trimMaps)
    // map without the ids that are gone (not in `live`, and not newer than `last`); null: nothing to take out
    function trimmed(map, live, last) {
        const gone = Object.keys(map).filter(k => !live.has(String(k)) && Number(k) <= last);
        if (!gone.length) return null;
        const out = Object.assign({}, map);
        for (const k of gone) delete out[k];
        return out;
    }
    function trimMaps() {
        const live = new Set(all.map(n => String(n.id)));
        for (const n of server.trackedNotifications.values) if (n.id > lastId) lastId = n.id;
        for (const name of ["times", "streamFor", "senders", "foldedInto", "alsoFrom", "forgotten"]) {
            const t = trimmed(root[name], live, lastId);
            if (t) root[name] = t;
        }
    }
    // what the bell shows: all but those a mode holds back
    // (not what a pill on the bar shows itself, nor the same news a second time)
    readonly property var list: all.filter(n => !held.includes(n) && !foldedInto[n.id] && !claimed(n))
    readonly property int count: list.length

    // ── popups: at most 4; more wait their turn (each stays popupSeconds), "+N" on the stack's edge ──
    property var popups: []
    property var queue: []              // waiting, oldest first
    property int extra: 0               // a mode's that didn't come up as popups (in the bell)
    property var replying: null        // the notification whose reply box is open (needs the keyboard)
    property string popupScreen: ""     // the monitor that was focused when the latest one arrived
    signal arrived(var n)       // a popup came (the bell on popupScreen says it to a screen reader)
    // at most 4 a stream; more wait their turn in it
    function pop(n) {
        popupScreen = Hyprland.focusedMonitor?.name ?? "";
        const st = streamOf(n);
        if (streamFor[n.id] !== st) { const f = Object.assign({}, streamFor); f[n.id] = st; streamFor = f }
        const mine = popups.filter(p => streamOfShown(p) === st);
        if (mine.includes(n) || mine.length < 4) {
            popups = [n].concat(popups.filter(p => p !== n));      // replaced → back on top
        } else if (n.urgency === NotificationUrgency.Critical) {
            // a critical one doesn't wait: the oldest of its stream that isn't critical waits again instead
            const out = mine.slice().reverse().find(p => p.urgency !== NotificationUrgency.Critical);
            if (out) { popups = [n].concat(popups.filter(p => p !== out)); queue = [out].concat(queue) }
            else popups = [n].concat(popups);
        } else {
            if (!queue.includes(n)) queue = queue.concat([n]);
            return;                                                  // said when it comes up
        }
        arrived(n);
    }
    function unpop(n) {
        if (queue.includes(n)) queue = queue.filter(p => p !== n);
        if (!popups.includes(n)) return;
        const st = streamOfShown(n);
        popups = popups.filter(p => p !== n);
        if (n.transient) n.expire();     // transient ones never go into the history
        const next = queue.find(q => streamOfShown(q) === st);
        if (next) { queue = queue.filter(q => q !== next); pop(next) }
        if (!popups.length) extra = 0;
    }
    // waiting, and a mode's kept back ("+N"): the bell's, and each placed stream's
    readonly property int more: queue.filter(q => atBell(streamOfShown(q))).length + extra
    function moreIn(name) { return queue.filter(q => streamOfShown(q) === name).length }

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
        // what was folded into it goes with it
        for (const id of Object.keys(foldedInto).filter(id => foldedInto[id] === n.id)) {
            const o = all.find(x => String(x.id) === id);
            if (o && o !== n) dismiss(o);
        }
        if (n.restored) restored = restored.filter(r => r !== n);
        else n.dismiss();
    }
    function clearAll() { popups = []; queue = []; extra = 0; list.slice().forEach(n => { if (!n.resident) dismiss(n) }) }
    // ⚙ → Privacy → Forget everything: every one kept, not only the bell's (held by a mode, folded, a
    // pill's own, the restored); a resident one stays on screen (its app owns it) but out of the saved
    // history from now on, and the history file is written at once, not after the list settles
    property var forgotten: ({})            // live ids kept out of notif-history.json
    function forgetAll() {
        const keep = {};
        for (const n of all.slice()) {
            if (n.resident && !n.restored) keep[n.id] = true;
            else if (n.restored) restored = restored.filter(r => r !== n);
            else { unpop(n); n.dismiss() }
        }
        held = []; missed = []; popups = []; queue = []; extra = 0;
        forgotten = keep;
        saveHistory();
    }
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
            replier.createObject(root, { command: ["python3", "-I", helper, "reply", appKey(n)].concat(senderPids(n)), text: text }).running = true;
        }
        done(n);
    }

    // notif-helper.py reply, the text on its stdin (a command line anyone on the computer can read)
    Component {
        id: replier
        Process {
            property string text
            stdinEnabled: true
            onStarted: { write(text); stdinEnabled = false }      // (closed: the script reads to the end)
            onExited: destroy()
        }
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
        function dnd(): string { root.toggleDnd(); return dndState() }
        function setDnd(on: bool): string { root.setDnd(on); return dndState() }
        function dndState(): string { return root.dnd ? "on" : "off" }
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
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("notification", () => Language.t("notification.the_notifications_kept_in_the_bell"), () => { root.forgetAll() }) }

}
