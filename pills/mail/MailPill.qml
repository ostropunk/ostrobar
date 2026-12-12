import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import qs.elements
import qs.pills.mail

// Mail — a pill of the Signal / mail / notifications box (CardPill in a PillBox).
// Backend: Mail.qml → scripts/mail.py (IMAP/SMTP via aerc's account).
//   pill   : envelope + unread count (lock = waiting for the password; click it to unlock)
//   hover  : the newest unread mail in the inbox, in the box's card; click one to read it
//   click  : the client, a panel centred under the bar — folders · messages ·
//            reading pane / compose, search on top
// Keys in the client (when no text field has focus):
//   ↑/↓ j/k move · Enter open · r reply · R reply all · f forward · c new mail
//   a/e archive · Del delete · u read/unread · s star · / search · F5 refresh · Esc close
//   F11 / z full screen · Shift+U only unread
// While writing: Ctrl+Enter sends, Esc cancels.
// Pictures: attached and inline ones show right away; pictures from the web only after
// "Show pictures" (they're often trackers) or always for senders you've allowed.
CardPill {
    id: root
    accessibleName: Language.t("mail.mail")      // for screen readers
    onOpenChanged: if (open) Mail.retry()       // given up on mail.py: try again now (Mail.qml)

    // ───────── state ─────────
    // hover: the newest unread in the box's card · click: the client in a panel under the bar
    closeDelay: 450
    peekWidth: Theme.card("S")
    peekHeight: Theme.px(34) + Math.max(1, Math.min(8, Mail.unreadList.length)) * Theme.px(46) + (Mail.unread > Mail.unreadList.length ? Theme.px(22) : 0) + Theme.px(10)
    fullStyle: "panel"
    panelAlign: "bar"
    fullWidth: fullscreen ? (window?.width ?? 2560) - Theme.px(24) : Theme.card("XL")
    fullHeight: fullscreen ? (window?.screen?.height ?? 1440) - Theme.barHeight - Theme.panelGap - Theme.panelMargin : Theme.px(640)
    onModeChanged: {
        if (mode === 2) {
            root.takeFocus();
            if (messages.length === 0 || folder !== "INBOX" && !everOpened) loadList(true);
            everOpened = true;
        }
        if (mode === 1) Mail.refreshUnread();
    }
    property bool everOpened: false
    property bool fullscreen: false
    property bool showRemote: false     // web pictures in the open message
    onPinnedChanged: if (!pinned) composing = false

    Connections {
        target: Mail
        function onToggleRequested() { if (root.here) root.pinned = !root.pinned }
        function onFullscreenRequested() { if (root.here) { if (root.mode === 2) root.fullscreen = !root.fullscreen; else { root.fullscreen = true; root.pinned = true } } }
        function onComposeRequested(draft) { if (root.here) { root.pinned = true; root.startDraft("new", draft) } }
        function onOpenRequested(folder, uid) {
            if (!root.here) return;
            root.showMessage(folder, uid);
        }
        function onChanged(folder) {
            if (root.mode === 2 && root.query === "" && (folder === "" || folder === root.folder)) root.loadList(true, true);
        }
    }

    // ───────── data ─────────
    property string folder: "INBOX"
    readonly property var folderInfo: Mail.folders.find(f => f.name === folder) ?? { label: Language.t("mail.inbox"), role: "inbox" }
    property string query: ""
    property var messages: []
    property int total: 0
    property bool loading: false
    property string listError: ""
    property string selUid: ""
    property var message: null
    property bool msgLoading: false
    property string msgError: ""
    property string notice: ""          // "Sent" and similar, a few seconds
    Timer { id: noticeTimer; interval: 3500; onTriggered: root.notice = "" }
    function say(t) { notice = t; noticeTimer.restart() }

    // replace the list without jumping back to the top (a new array resets the ListView)
    // The same rows again (a "changed" from the mail process with nothing new: a flag it set itself,
    // the 20-minute check) leave the list alone: a new array rebuilds every row, and the pointer over
    // the list flickered between the arrow and the hand each time.
    function setMessages(arr) {
        if (JSON.stringify(arr) === JSON.stringify(messages)) return;
        const l = full ? full.listItem : null;      // (the client's view exists only while it's open)
        const y = l ? l.contentY : 0;
        messages = arr;
        if (l) { l.forceLayout(); l.contentY = Math.max(0, Math.min(y, l.contentHeight - l.height)) }
    }
    // the list's filter (the chips over it): all | unread | starred | attachment (mail.py FILTERS)
    property string filter: "all"
    function setFilter(f) { filter = f; composing = false; loadList(true) }

    property int listToken: 0
    function loadList(reset, keepSelection) {
        const token = ++listToken;
        if (reset) { if (!keepSelection) { selUid = ""; message = null } listError = "" }
        loading = true;
        Mail.request("list", { folder: folder, query: query, filter: filter, offset: reset ? 0 : messages.length, limit: 60 }, (ok, d) => {
            if (token !== listToken) return;
            loading = false;
            if (!ok) { listError = d; return }
            total = d.total;
            let rows = reset ? d.messages : messages.concat(d.messages);
            // the open message no longer matches the list (read in the Unread view, which is what
            // opening it does): it stays open, and its row stays where it was until you move on
            if (reset && keepSelection && selUid && !rows.some(m => m.uid === selUid)) {
                const i = messages.findIndex(m => m.uid === selUid);
                if (message && message.uid === selUid && i >= 0) {
                    rows = rows.slice();
                    rows.splice(Math.min(i, rows.length), 0, Object.assign({}, messages[i], { seen: message.seen }));
                } else { selUid = ""; message = null }
            }
            if (reset && !keepSelection) { if (JSON.stringify(rows) !== JSON.stringify(messages)) messages = rows }
            else setMessages(rows);
        });
    }
    function pickFolder(name) { folder = name; query = ""; if (full) full.searchFieldItem.text = ""; composing = false; loadList(true) }
    function search(q) { query = q.trim(); composing = false; loadList(true) }

    property int msgToken: 0
    function openMessage(m) {
        if (!m) return;
        composing = false;
        selUid = m.uid;
        const token = ++msgToken;
        msgLoading = true; msgError = "";
        Mail.request("get", { folder: query ? (Mail.folders.find(f => f.role === "all")?.name ?? folder) : folder, uid: m.uid }, (ok, d) => {
            if (token !== msgToken) return;
            msgLoading = false;
            if (!ok) { msgError = d; message = null; return }
            message = d;
            showRemote = Mail.trustsImages(d.from?.addr ?? "");
            patch(m.uid, { seen: true });
            if (full) full.readerItem.contentY = 0;
        });
    }
    function showMessage(f, uid) {   // from a notification / the hover card
        pinned = true;
        if (folder !== f || query !== "") { folder = f; query = ""; if (full) full.searchFieldItem.text = ""; loadList(true) }
        openMessage({ uid: uid });
    }
    function patch(uid, fields) {
        setMessages(messages.map(m => m.uid === uid ? Object.assign({}, m, fields) : m));
        if (message && message.uid === uid) message = Object.assign({}, message, fields);
    }
    readonly property int selIndex: messages.findIndex(m => m.uid === selUid)
    function step(dir) {
        const i = Math.max(0, Math.min(messages.length - 1, (selIndex < 0 ? (dir > 0 ? -1 : 0) : selIndex) + dir));
        if (messages[i]) { openMessage(messages[i]); if (full) full.listItem.positionViewAtIndex(i, ListView.Contain) }
    }
    readonly property string msgFolder: message?.folder ?? folder

    // ── organise ──
    function move(to) {
        if (!message) return;
        const uid = message.uid, i = selIndex;
        Mail.request("move", { folder: msgFolder, uids: [uid], to: to }, ok => {
            if (!ok) return;
            say(to === "archive" ? Language.t("mail.archived") : to === "trash" ? Language.t("mail.deleted") : Language.t("mail.moved"));
        });
        setMessages(messages.filter(m => m.uid !== uid));
        total = Math.max(0, total - 1);
        message = null; selUid = "";
        const next = messages[Math.min(i, messages.length - 1)];
        if (next) openMessage(next);
    }
    function toggle(flag) {
        if (!message) return;
        const on = !message[flag];
        Mail.request("flag", { folder: msgFolder, uids: [message.uid], flag: flag, on: on });
        patch(message.uid, flag === "seen" ? { seen: on } : { flagged: on });
    }

    // ── compose ──
    property bool composing: false
    property bool sending: false
    property string composeError: ""
    property var draftMeta: ({})
    property var attachments: []    // [{path, name, size}] for the mail being written
    // new: an empty mail, or one with draft's { subject, body } (Send to → Mail)
    function startDraft(kind, draft) {
        composeError = "";
        attachments = [];
        if (!full) return;                  // (writing happens in the client's view)
        if (kind === "new") {
            draftMeta = {};
            full.toFieldItem.text = ""; full.ccFieldItem.text = "";
            full.subjectFieldItem.text = draft?.subject ?? ""; full.bodyEditItem.text = draft?.body ?? "";
            composing = true;
            Qt.callLater(() => { if (full) full.toFieldItem.input.forceActiveFocus() });
            return;
        }
        if (!message) return;
        Mail.request("draft", { kind: kind, folder: msgFolder, uid: message.uid }, (ok, d) => {
            if (!ok || !full) return;
            draftMeta = { inReplyTo: d.inReplyTo, references: d.references, replyUid: d.replyUid, replyFolder: d.replyFolder };
            full.toFieldItem.text = d.to; full.ccFieldItem.text = d.cc; full.subjectFieldItem.text = d.subject; full.bodyEditItem.text = d.body;
            showCc = d.cc !== "";
            composing = true;
            Qt.callLater(() => {
                if (!full) return;
                if (kind === "forward") full.toFieldItem.input.forceActiveFocus();
                else { full.bodyEditItem.forceActiveFocus(); full.bodyEditItem.cursorPosition = 0 }
            });
        });
    }
    property bool showCc: false
    function send() {
        if (sending || !full) return;
        const toField = full.toFieldItem, ccField = full.ccFieldItem, subjectField = full.subjectFieldItem, bodyEdit = full.bodyEditItem;
        if (toField.text.trim() === "" && ccField.text.trim() === "") { composeError = Language.t("mail.add_a_recipient"); return }
        sending = true; composeError = "";
        Mail.request("send", Object.assign({ to: toField.text, cc: ccField.text, subject: subjectField.text, body: bodyEdit.text,
                                             attachments: attachments.map(a => a.path) }, draftMeta), (ok, d) => {
            sending = false;
            if (!ok) { composeError = d; return }
            composing = false;
            if (draftMeta.replyUid) patch(draftMeta.replyUid, { answered: true });
            say(Language.t("mail.sent"));
            root.takeFocus();
        });
    }
    function cancelDraft() { composing = false; composeError = ""; root.takeFocus() }

    // attaching: the desktop portal's file chooser (elements/scripts/pickfiles.py, shared; zenity without a portal).
    // The card's focus grab is paused meanwhile, so the dialog can take clicks without closing it.
    // Full screen steps down for it: the bar is drawn above every window, and would hide the dialog
    // (hyprland.lua floats it below the normal-size panel).
    property bool fullscreenBeforePick: false
    property Item focusBeforePick: null     // the field you were in gets the keyboard back
    function attach() {
        if (picker.running) return;
        focusBeforePick = root.Window.activeFocusItem;
        fullscreenBeforePick = fullscreen;
        fullscreen = false;
        root.grabPaused = true;
        picker.running = true;
    }
    function unattach(path) { attachments = attachments.filter(a => a.path !== path) }
    Process {
        id: picker
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/pickfiles.py"), "--title", Language.t("mail.attach_files")]
        stdout: SplitParser {
            onRead: line => {
                let f;
                try { f = JSON.parse(line) } catch (e) { return }
                if (!root.attachments.some(a => a.path === f.path)) root.attachments = root.attachments.concat([f]);
            }
        }
        stderr: SplitParser { onRead: line => console.warn("pickfiles:", line) }
        onExited: {
            root.grabPaused = false;
            if (root.fullscreenBeforePick && root.pinned) root.fullscreen = true;
            if (!root.pinned) return;
            if (root.focusBeforePick) root.focusBeforePick.forceActiveFocus();
            else root.takeFocus();
        }
    }


    // ───────── building blocks ─────────
    component Btn: Rectangle {
        id: b
        property string label
        property bool accent: false
        property bool active: false
        property string hint                 // for screen readers when the label is only an icon
        property bool toggleable: false      // on/off (unread only, starred …): a screen reader says which
        signal clicked
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: b.hint || Accessibility.clean(b.label)
        Accessible.checkable: b.toggleable
        Accessible.checked: b.active
        Accessible.ignored: !visible
        Accessible.onPressAction: b.clicked()
        width: bt.implicitWidth + Theme.px(16); height: Theme.px(26); radius: Theme.px(6)
        color: bm.containsMouse ? (accent ? Theme.accent : Theme.border) : accent ? Theme.border : active ? Theme.bgHigh : "transparent"
        Text {
            id: bt
            anchors.centerIn: parent
            text: b.label
            color: bm.containsMouse && b.accent ? Theme.textOnAccent : b.active ? Theme.yellow : Theme.text
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
        }
        MouseArea { id: bm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: b.clicked() }
    }
    // To/Cc with address suggestions (Tab / Enter / click to take one)
    component AddressField: MailField {
        id: af
        property int pick: 0
        readonly property string token: (text.split(",").pop() ?? "").trim().toLowerCase()
        readonly property var matches: token.length < 2 ? [] : Mail.contacts.filter(c =>
            c.addr.includes(token) || c.name.toLowerCase().split(/\s+/).some(w => w.startsWith(token)) || c.name.toLowerCase().startsWith(token)).slice(0, 6)
        readonly property bool suggesting: input.activeFocus && matches.length > 0
        onTokenChanged: pick = 0
        function take(c) {
            const parts = text.split(",");
            parts.pop();
            const formatted = c.name ? `${c.name.includes(",") ? '"' + c.name + '"' : c.name} <${c.addr}>` : c.addr;
            text = parts.map(p => p.trim()).filter(p => p).concat([formatted]).join(", ") + ", ";
            input.cursorPosition = text.length;
        }
        onKey: e => {
            if (!af.suggesting) return;
            if (e.key === Qt.Key_Down) { af.pick = (af.pick + 1) % af.matches.length; e.accepted = true }
            else if (e.key === Qt.Key_Up) { af.pick = (af.pick + af.matches.length - 1) % af.matches.length; e.accepted = true }
            else if (e.key === Qt.Key_Tab || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { af.take(af.matches[af.pick]); e.accepted = true }
        }
        z: suggesting ? 50 : 0
        Rectangle {
            visible: af.suggesting
            y: af.height + 2; x: Theme.px(56)
            width: af.width - Theme.px(56); height: sugCol.implicitHeight + Theme.px(8)
            radius: Theme.px(7); color: Theme.bgRaised
            border.width: Theme.px(1); border.color: Theme.border
            Column {
                id: sugCol
                x: Theme.px(4); y: Theme.px(4); width: parent.width - Theme.px(8)
                Repeater {
                    model: af.matches
                    delegate: Rectangle {
                        required property var modelData
                        required property int index
                        width: sugCol.width; height: Theme.px(34); radius: Theme.px(5)
                        color: index === af.pick || sgm.containsMouse ? Theme.bgHigh : "transparent"
                        Text {
                            x: Theme.px(8); y: Theme.px(3); width: parent.width - Theme.px(16); elide: Text.ElideRight
                            text: parent.modelData.name || parent.modelData.addr
                            color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        }
                        Text {
                            x: Theme.px(8); y: Theme.px(18); width: parent.width - Theme.px(16); elide: Text.ElideRight
                            visible: parent.modelData.name !== ""
                            text: parent.modelData.addr
                            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                        }
                        MouseArea { id: sgm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: af.take(parent.modelData) }
                    }
                }
            }
        }
    }

    // body text → rich text: links clickable (in the theme's aqua, like links elsewhere in the
    // bar), quoted lines dimmed, whitespace kept, pictures in place (\ue000n\ue001 markers)
    function richBody(t, images, maxW, remoteOk, links) {
        const esc = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        const a = (href, text) => `<a href="${href}" style="color:${Theme.accent}; text-decoration:none">${text}</a>`;
        const img = n => {
            const im = (images ?? [])[n];
            if (!im || !im.src) return "";
            if (im.remote && !remoteOk) return `<span style="color:${Theme.textFaint}">[${esc(im.alt || Language.t("mail.picture"))}]</span>`;
            const w = im.w > 0 ? Math.min(im.w, maxW) : 0;
            return `<img src="${im.src.replace(/"/g, "%22")}"${w ? ` width="${w}"` : ""}>`;
        };
        const lines = (t || "").split("\n").map(l => {
            let e = esc(l).replace(/(https?:\/\/[^\s<>"()\ue000-\ue004]+[^\s<>"().,;:!?'\ue000-\ue004])/g, (m, u) => a(u, u))
                          .replace(/(^|[\s(])(mailto:)?([\w.+-]+@[\w-]+\.[\w.-]+\w)/g, (m, pre, mt, ad) => pre + a("mailto:" + ad, ad))
                          .replace(/\ue000(\d+)\ue001/g, (m, n) => img(Number(n)))
                          // links from the HTML: just their text; the address shows at the bottom on hover
                          .replace(/\ue002(\d+)\ue003([^\ue004]*)\ue004/g, (m, n, text) => {
                              const href = (links ?? [])[Number(n)];
                              return href ? a(href.replace(/"/g, "%22"), text) : text;
                          });
            return /^\s*&gt;/.test(e) ? `<span style="color:${Theme.textDim}">${e}</span>` : e;
        });
        return `<div style="white-space:pre-wrap">${lines.join("\n")}</div>`;
    }
    function people(list) { return (list ?? []).map(a => a.name ? `${a.name} <${a.addr}>` : a.addr).join(", ") }

    // ───────── the pill ─────────
    tab: TabRow {
        id: segRow
        spacing: Theme.space(1)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: Mail.state === "locked" ? Theme.icon("mailLocked") : Mail.state === "error" ? Theme.icon("mailError")
                : Mail.unread > 0 ? Theme.icon("mailUnread") : Theme.icon("mail")
            color: root.tabHovered ? Theme.buttonText
                 : root.mode === 2 ? Theme.yellow
                 : Mail.state === "error" ? Theme.error
                 : Mail.unread > 0 ? Theme.accent : Mail.ready ? Theme.text : Theme.textFaint
            icon: true
            Badge { count: Mail.unread }
        }
        Glyph {
            visible: Mail.unread > 0
            anchors.verticalCenter: parent.verticalCenter
            text: Mail.unread
            color: Theme.text
        }
    }

    // the envelope: a click unlocks while the password is missing, else pins as usual
    onClicked: m => { if (Mail.state === "locked") { Mail.unlock(); m.accepted = true } }

    // the client's keys (when no text field has focus)
    onKeyPressed: e => {
        if (root.mode !== 2) return;
        const ctrl = e.modifiers & Qt.ControlModifier, shift = e.modifiers & Qt.ShiftModifier;
        if (e.key === Qt.Key_Escape) { if (root.composing) root.cancelDraft(); else root.pinned = false }
        else if (root.composing) return;
        else if (e.key === Qt.Key_Down || e.key === Qt.Key_J) root.step(1);
        else if (e.key === Qt.Key_Up || e.key === Qt.Key_K) root.step(-1);
        else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) root.openMessage(root.messages[Math.max(0, root.selIndex)]);
        else if (e.key === Qt.Key_R && shift) root.startDraft("replyall");
        else if (e.key === Qt.Key_R) root.startDraft("reply");
        else if (e.key === Qt.Key_F && !ctrl) root.startDraft("forward");
        else if (e.key === Qt.Key_C || e.key === Qt.Key_N) root.startDraft("new");
        else if (e.key === Qt.Key_A || e.key === Qt.Key_E) root.move("archive");
        else if (e.key === Qt.Key_Delete || e.key === Qt.Key_NumberSign) root.move("trash");
        else if (e.key === Qt.Key_U && shift) root.setFilter(root.filter === "unread" ? "all" : "unread")
        else if (e.key === Qt.Key_U) root.toggle("seen");
        else if (e.key === Qt.Key_S) root.toggle("flagged");
        else if ((e.key === Qt.Key_Slash || (ctrl && e.key === Qt.Key_F)) && full) full.searchFieldItem.input.forceActiveFocus();
        else if (e.key === Qt.Key_F5) { Mail.refreshFolders(); root.loadList(true, true) }
        else if (e.key === Qt.Key_F11 || e.key === Qt.Key_Z) root.fullscreen = !root.fullscreen;
        else return;
        e.accepted = true;
    }

    // ───── hover: newest unread ─────
    peekView: Component { Item {
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Mail.ready ? (Mail.unread > 0 ? Language.t("mail.unread", { unread: Mail.unread }) : Language.t("mail.inbox")) : Language.t("mail.mail")
        }
        CardHeaderRow {   // the account, at the row's far end
            pill: root
            Text {
                text: Mail.address
                color: Theme.textFaint; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            }
        }
        Text {   // locked / error / nothing unread
            visible: !Mail.ready || Mail.unreadList.length === 0
            x: Theme.px(16); y: Theme.px(40); width: parent.width - Theme.px(32)
            wrapMode: Text.Wrap
            text: Mail.state === "locked" ? Language.t("mail.waiting_for_keepassxc_unlock_it_to") + (Mail.error ? "\n" + Mail.error : "")
                : Mail.state === "error" ? Mail.error
                : Mail.state === "unset" ? Language.t("mail.mail_isn_t_set_up_yet", { py: "python3 ~/.config/quickshell/ostrobar/pills/mail/scripts/setup.py" })
                : !Mail.ready ? Language.t("mail.connecting")
                : Language.t("mail.no_unread_mail")
            color: Mail.state === "error" ? Theme.error : Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        CardList {   // the newest unread, ↑/↓
            visible: Mail.ready
            x: Theme.px(8); y: Theme.px(30); width: parent.width - Theme.px(16)
            spacing: 0
            announcePosition: true
            Repeater {
                model: Mail.unreadList.slice(0, 8)
                delegate: Rectangle {
                    required property var modelData
                    width: parent.width; height: Theme.px(46); radius: Theme.px(8)
                    color: um.containsMouse ? Theme.bgRaised : "transparent"
                    Text {
                        x: Theme.px(10); y: Theme.px(6); width: parent.width - Theme.px(80); elide: Text.ElideRight
                        text: Mail.who(parent.modelData.from)
                        color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
                    }
                    Text {
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(2); y: Theme.px(7)
                        text: Mail.when(parent.modelData.date)
                        color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                    Text {
                        x: Theme.px(10); y: Theme.px(24); width: parent.width - Theme.px(20); elide: Text.ElideRight
                        text: parent.modelData.subject || Language.t("mail.no_subject")
                        color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    MouseArea { id: um; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.showMessage("INBOX", parent.modelData.uid) }
                }
            }
            Text {
                visible: Mail.unread > Mail.unreadList.length
                x: Theme.px(10); height: Theme.px(22); verticalAlignment: Text.AlignVCenter
                text: Language.t("mail.more_click_the_envelope", { count: Mail.unread - Mail.unreadList.length })
                color: Theme.textFaint; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            }
        }
    } }

    // the client, in a panel under the bar (PillBox → BridgeCard)
    fullView: Component { Item {
        readonly property Item listItem: list     // (the pill reaches it: MailPill's functions)
        readonly property Item readerItem: reader     // (the pill reaches it: MailPill's functions)
        readonly property Item searchFieldItem: searchField     // (the pill reaches it: MailPill's functions)
        readonly property Item toFieldItem: toField     // (the pill reaches it: MailPill's functions)
        readonly property Item ccFieldItem: ccField     // (the pill reaches it: MailPill's functions)
        readonly property Item subjectFieldItem: subjectField     // (the pill reaches it: MailPill's functions)
        readonly property Item bodyEditItem: bodyEdit     // (the pill reaches it: MailPill's functions)
        id: full
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        // the keyboard (elements/CardNavigation.js): the top bar's buttons, then the panes side by side
        readonly property string cardLayout: "list"

        // top bar: folder name · notice · search · new · refresh
        CardHeading {
            pill: root
            text: root.query ? Language.t("mail.search", { query: root.query }) : root.folderInfo.label
            width: Theme.px(330)
        }
        Text {   // (on the title's row)
            x: Theme.px(360); y: Theme.panelRowY; height: Theme.panelRow; verticalAlignment: Text.AlignVCenter
            text: Mail.lastError || root.notice
            color: Mail.lastError ? Theme.error : Theme.success
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
            width: Theme.px(200); elide: Text.ElideRight
        }
        CardHeaderRow {
            pill: root
            MailField {
                id: searchField
                width: Theme.px(250); height: Theme.px(26)
                placeholder: Theme.icon("search") + "  " + (Mail.gmail ? Language.t("mail.search_gmail_syntax") : Language.t("mail.search_2"))
                onAccepted: { root.search(text); root.takeFocus() }
                onKey: e => { if (e.key === Qt.Key_Escape) { text = ""; if (root.query) root.search(""); root.takeFocus(); e.accepted = true } }
            }
            Btn { label: Theme.icon("compose") + "  " + Language.t("mail.new"); accent: true; onClicked: root.startDraft("new") }
            Btn { label: Theme.icon("refresh"); hint: Language.t("mail.refresh"); onClicked: { Mail.refreshFolders(); root.loadList(true, true) } }
            Btn { label: root.fullscreen ? Theme.icon("fullscreenExit") : Theme.icon("fullscreen"); hint: Language.t("mail.full_screen"); toggleable: true; active: root.fullscreen; onClicked: root.fullscreen = !root.fullscreen }
        }

        readonly property int listW: root.fullscreen ? Theme.px(460) : Theme.px(344)
        readonly property int paneX: Theme.px(194) + listW + Theme.px(16)
        Item {   // the panes: folders, messages, the message (or a new one); the wrapper changes nothing on screen
            readonly property string cardLayout: "columns"
            width: parent.width; height: parent.height
            // folders
            Flickable {
                id: folderList
                x: Theme.px(8); y: Theme.px(40)
                width: Theme.px(172); height: parent.height - y - Theme.px(10)
                contentHeight: folderCol.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                CardList {
                    id: folderCol
                    width: parent.width
                    spacing: Theme.px(1)
                    Repeater {
                        model: Mail.folders
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool cur: modelData.name === root.folder && !root.query
                            width: folderCol.width; height: Theme.px(28); radius: Theme.px(6)
                            color: cur ? Theme.bgHigh : fm.containsMouse ? Theme.bgRaised : "transparent"
                            Text {
                                x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                                width: parent.width - Theme.px(16) - cnt.width
                                elide: Text.ElideRight
                                text: Mail.folderIcon(parent.modelData.role) + "  " + parent.modelData.label
                                color: parent.cur ? Theme.accent : Theme.text
                                font.family: Theme.font; font.pixelSize: Theme.fs("body")
                            }
                            Text {
                                id: cnt
                                anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                                anchors.verticalCenter: parent.verticalCenter
                                visible: parent.modelData.unread > 0
                                text: parent.modelData.unread
                                color: Theme.warning; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            RowArea { id: fm; onClicked: root.pickFolder(parent.modelData.name) }
                        }
                    }
                }
            }
            Rectangle { x: Theme.px(186); y: Theme.px(40); width: Theme.px(1); height: parent.height - Theme.px(50); color: Theme.bgHigh }

            // messages: what to show (the filters), then the list
            Item {
                readonly property string cardLayout: "list"     // (placed by hand: the wrapper changes nothing on screen)
                width: parent.width; height: parent.height
                CardFlow {   // (wraps where the words are long)
                    id: filterRow
                    x: Theme.px(194); y: Theme.px(40)
                    width: full.listW
                    spacing: Theme.space(1)
                    Repeater {
                        model: [["all", Language.t("mail.all")], ["unread", Language.t("mail.unread_2")], ["starred", Language.t("mail.starred")], ["attachment", Language.t("mail.with_attachments")]]
                        Chip {
                            required property var modelData
                            height: Theme.px(22)
                            text: modelData[1]
                            selected: root.filter === modelData[0]
                            accent: Theme.yellow
                            onClicked: if (!selected) root.setFilter(modelData[0])
                        }
                    }
                }
                ListView {
                    id: list
                    readonly property string cardLayout: "list"
                    readonly property bool announcePosition: true
                    x: Theme.px(194); y: filterRow.y + filterRow.height + Theme.px(8)
                    width: full.listW; height: parent.height - y - Theme.px(10)
                    clip: true
                    spacing: Theme.space(0.5)
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.messages
                    onAtYEndChanged: if (atYEnd && !root.loading && root.messages.length < root.total) root.loadList(false)
                    delegate: Rectangle {
                        id: row
                        required property var modelData
                        required property int index
                        readonly property bool cur: modelData.uid === root.selUid
                        width: list.width; height: Theme.px(50); radius: Theme.px(8)
                        color: cur ? Theme.bgHigh : rm.containsMouse ? Theme.bgRaised : "transparent"
                        Rectangle {   // unread dot
                            visible: !row.modelData.seen
                            x: Theme.px(6); y: Theme.px(12); width: Theme.px(6); height: Theme.px(6); radius: Theme.px(3)
                            color: Theme.accent
                        }
                        Text {
                            x: Theme.px(18); y: Theme.px(6)
                            width: parent.width - x - dateText.width - Theme.px(16)
                            elide: Text.ElideRight
                            text: (row.modelData.answered ? Theme.icon("reply") + " " : "") + (root.folderInfo.role === "sent" || root.folderInfo.role === "drafts"
                                  ? Language.t("mail.to", { people: root.people(row.modelData.to) }) : Mail.who(row.modelData.from))
                            color: Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: !row.modelData.seen
                        }
                        Text {
                            id: dateText
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2); y: Theme.px(7)
                            text: Mail.when(row.modelData.date)
                            color: row.modelData.seen ? Theme.textFaint : Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                        }
                        Text {
                            x: Theme.px(18); y: Theme.px(26)
                            width: parent.width - x - Theme.px(36)
                            elide: Text.ElideRight
                            text: row.modelData.subject || Language.t("mail.no_subject")
                            color: row.modelData.seen ? Theme.textDim : Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        Text {
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2); y: Theme.px(26)
                            text: (row.modelData.attachment ? Theme.icon("attachment") : "") + (row.modelData.flagged ? " " + Theme.icon("star") : "")
                            color: row.modelData.flagged ? Theme.yellow : Theme.textDim
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        RowArea { id: rm; onClicked: root.openMessage(row.modelData)
                                    readonly property Item navUseGoesTo: pane }   // Enter: into the message, once it's there
                    }
                    footer: Item {
                        width: list.width; height: Theme.px(34)
                        Text {
                            anchors.centerIn: parent
                            // (not set up: said once, in the reading pane, not as an error here too)
                            visible: Mail.state !== "unset"
                            text: root.loading ? Language.t("mail.loading") : root.listError ? root.listError
                                : root.messages.length === 0 ? (root.query ? Language.t("mail.no_matches") : root.filter === "unread" ? Language.t("mail.no_unread_mail") : root.filter === "starred" ? Language.t("mail.no_starred_mail")
                                  : root.filter === "attachment" ? Language.t("mail.no_mail_with_attachments") : Language.t("mail.nothing_here"))
                                : root.messages.length < root.total ? "" : Language.t("mail.messages", { total: root.total })
                            color: root.listError ? Theme.error : Theme.textFaint
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                    }
                }
            }
            Rectangle { x: full.paneX - Theme.px(10); y: Theme.px(40); width: Theme.px(1); height: parent.height - Theme.px(50); color: Theme.bgHigh }

            // ───── reading pane ─────
            Item {
                id: pane
                x: full.paneX; y: Theme.px(40)
                width: parent.width - x - Theme.px(12); height: parent.height - y - Theme.px(10)
                visible: !root.composing
                // the keyboard goes in here once the message asked for is there (Bar.qml, navUseGoesTo)
                readonly property bool navReady: !!root.message && !root.msgLoading
                readonly property string cardLayout: "list"     // the head (and its buttons), then the message

                Text {
                    visible: !root.message
                    anchors.centerIn: parent
                    width: Math.min(implicitWidth, parent.width - Theme.px(48))
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    text: root.msgLoading ? Language.t("mail.loading") : root.msgError || (Mail.ready ? Language.t("mail.pick_a_message") : Mail.state === "unset" ? Language.t("mail.mail_isn_t_set_up_yet", { py: "python3 ~/.config/quickshell/ostrobar/pills/mail/scripts/setup.py" }) : Mail.error || Language.t("mail.connecting"))
                    color: root.msgError ? Theme.error : Theme.textFaint
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }

                Column {
                    id: head
                    visible: !!root.message
                    width: parent.width
                    spacing: Theme.space(1)
                    // a stop itself, holding the attachments and the buttons: ↓ goes into them, ↑ back
                    readonly property string cardLayout: "list"
                    // the first stop in a message: what it is, who from, when, to whom
                    readonly property bool navStop: visible && !root.msgLoading
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Heading
                    Accessible.name: !root.message ? "" : [root.message.subject || Language.t("mail.no_subject"),
                        Language.t("mail.from", { sender: root.message.from?.name || root.message.from?.addr || "" }),
                        Mail.when(root.message.date ?? 0, true),
                        Language.t("mail.to", { people: root.people(root.message.to) })].join(". ")
                    Accessible.ignored: !visible
                    Text {
                        width: parent.width
                        wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight
                        text: root.message?.subject || Language.t("mail.no_subject")
                        color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.px(15); font.bold: true
                    }
                    Item {
                        width: parent.width; height: Theme.px(18)
                        Text {
                            width: parent.width - when.width - Theme.px(10); elide: Text.ElideRight
                            text: (root.message?.from?.name ? root.message.from.name + "  " : "") + (root.message?.from?.addr ?? "")
                            color: Theme.accent; font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        }
                        Text {
                            id: when
                            anchors.right: parent.right
                            text: Mail.when(root.message?.date ?? 0, true)
                            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                    }
                    Text {
                        width: parent.width; elide: Text.ElideRight
                        text: Language.t("mail.to", { people: root.people(root.message?.to) }) + ((root.message?.cc ?? []).length ? "   " + Language.t("mail.cc", { people: root.people(root.message.cc) }) : "")
                        color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    CardFlow {   // attachments: click opens, right-click only saves
                        visible: (root.message?.attachments ?? []).length > 0
                        width: parent.width
                        spacing: Theme.space(1.5)
                        topPadding: Theme.space(0.5)
                        Repeater {
                            model: root.message?.attachments ?? []
                            delegate: Rectangle {
                                required property var modelData
                                width: Math.min(Theme.px(240), at.implicitWidth + Theme.px(18)); height: Theme.px(24); radius: Theme.px(6)
                                color: atm.containsMouse ? Theme.border : Theme.bgRaised
                                Text {
                                    id: at
                                    x: Theme.px(9); anchors.verticalCenter: parent.verticalCenter
                                    width: parent.width - Theme.px(18); elide: Text.ElideMiddle
                                    text: Theme.icon("attachment") + " " + parent.modelData.name + "  " + Mail.size(parent.modelData.size)
                                    color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                                MouseArea {
                                    id: atm
                                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    onClicked: m => Mail.request("attachment", { folder: root.msgFolder, uid: root.message.uid,
                                                                 index: parent.modelData.index, open: (m?.button ?? Qt.LeftButton) === Qt.LeftButton },
                                                                 (ok, d) => { if (ok) root.say(Language.t("mail.saved_to", { file: d.path.replace(/^.*\//, "") })) })
                                }
                            }
                        }
                    }
                    CardRow {   // actions
                        spacing: Theme.space(0.5)
                        topPadding: Theme.space(1)
                        Btn { label: Theme.icon("reply") + " " + Language.t("mail.reply"); onClicked: root.startDraft("reply") }
                        Btn { label: Theme.icon("replyAll") + " " + Language.t("mail.all"); onClicked: root.startDraft("replyall") }
                        Btn { label: Theme.icon("forward") + " " + Language.t("mail.forward"); onClicked: root.startDraft("forward") }
                        Item { width: Theme.px(8); height: Theme.px(1) }
                        Btn { label: Theme.icon("archive"); hint: Language.t("mail.archive"); onClicked: root.move("archive") }
                        Btn { label: Theme.icon("trash"); hint: Language.t("mail.move_to_trash"); onClicked: root.move("trash") }
                        Btn { label: root.message?.seen ? Theme.icon("mailRead") : Theme.icon("mailUnread"); hint: Language.t("mail.read"); toggleable: true; active: root.message?.seen ?? false; onClicked: root.toggle("seen") }
                        Btn { label: root.message?.flagged ? Theme.icon("star") : Theme.icon("starOutline"); hint: Language.t("mail.starred"); toggleable: true; active: root.message?.flagged ?? false; onClicked: root.toggle("flagged") }
                    }
                    Rectangle {   // pictures from the web are held back until asked for
                        readonly property int count: (root.message?.images ?? []).filter(i => i.remote).length
                        visible: count > 0 && !root.showRemote
                        width: parent.width; height: Theme.px(30); radius: Theme.px(7)
                        color: Theme.bgRaised
                        Text {
                            x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - x - picBtns.width - Theme.px(12); elide: Text.ElideRight
                            text: Theme.icon("image") + "  " + Language.t("mail.pictures_from_the_web_are_hidden", { count: parent.count })
                            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        CardRow {
                            id: picBtns
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Theme.space(0.5)
                            Btn { height: Theme.px(22); label: Language.t("mail.show"); onClicked: root.showRemote = true }
                            Btn { height: Theme.px(22); label: Language.t("mail.always_from_this_sender"); onClicked: { Mail.trustImages(root.message.from.addr); root.showRemote = true } }
                        }
                    }
                    Rectangle { width: parent.width; height: Theme.px(1); color: Theme.bgHigh }
                }
                Flickable {
                    id: reader
                    visible: !!root.message
                    // then the message itself, as plain text (the read-only text field isn't a stop of its own)
                    readonly property bool navStop: visible && !root.msgLoading
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Document
                    Accessible.name: { root.message; return bodyText.getText(0, bodyText.length).trim() }
                    Accessible.ignored: !visible
                    y: head.height + Theme.px(8)
                    width: parent.width; height: parent.height - y
                    contentHeight: readerCol.implicitHeight + 10
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    Column {
                        id: readerCol
                        width: reader.width - Theme.px(8)
                        spacing: Theme.space(3)
                        TextEdit {
                            id: bodyText
                            Accessible.name: Language.t("mail.the_message")
                            Accessible.ignored: !visible
                            width: parent.width
                            readOnly: true
                            selectByMouse: true
                            wrapMode: TextEdit.Wrap
                            textFormat: TextEdit.RichText
                            text: root.richBody(root.message?.body ?? "", root.message?.images, Math.max(Theme.px(100), reader.width - Theme.px(16)), root.showRemote, root.message?.links)
                            color: Theme.text
                            selectionColor: Theme.bgSelect
                            font.family: Theme.font; font.pixelSize: Theme.fs("body")
                            onLinkActivated: link => Share.openLink(link)
                            HoverHandler { cursorShape: bodyText.hoveredLink ? Qt.PointingHandCursor : Qt.IBeamCursor }
                        }
                        Flow {   // attached pictures; click opens them in the image viewer
                            visible: (root.message?.gallery ?? []).length > 0
                            width: parent.width
                            spacing: Theme.space(2)
                            Repeater {
                                model: root.message?.gallery ?? []
                                delegate: Rectangle {
                                    id: thumb
                                    required property var modelData
                                    readonly property real ratio: modelData.w > 0 && modelData.h > 0 ? modelData.w / modelData.h : 4 / 3
                                    height: Math.min(Theme.px(220), modelData.h || Theme.px(220))
                                    width: Math.min(readerCol.width, height * ratio)
                                    radius: Theme.px(8)
                                    color: Theme.bgRaised
                                    clip: true
                                    Image {
                                        anchors.fill: parent
                                        source: thumb.modelData.src
                                        fillMode: Image.PreserveAspectFit
                                        asynchronous: true
                                        sourceSize.height: Theme.px(440)
                                    }
                                    Rectangle {
                                        visible: thm.containsMouse && thumb.modelData.name !== ""
                                        anchors.bottom: parent.bottom
                                        width: parent.width; height: Theme.px(20)
                                        color: Qt.rgba(0, 0, 0, 0.55)
                                        Text {
                                            x: Theme.px(6); anchors.verticalCenter: parent.verticalCenter
                                            width: parent.width - Theme.px(12); elide: Text.ElideMiddle
                                            text: thumb.modelData.name
                                            color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                                        }
                                    }
                                    MouseArea { id: thm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: Qt.openUrlExternally(thumb.modelData.src) }
                                }
                            }
                        }
                    }
                    WheelHandler {   // a calmer scroll than Flickable's default
                        onWheel: e => { reader.contentY = Math.max(0, Math.min(reader.contentHeight - reader.height, reader.contentY - e.angleDelta.y)) }
                    }
                }
            }

            // ───── where a link goes (hover), like a browser's status bar ─────
            Rectangle {
                visible: !root.composing && bodyText.hoveredLink !== ""
                z: 30
                x: full.paneX - Theme.px(4)
                y: parent.height - height - Theme.px(8)
                width: Math.min(parent.width - x - Theme.px(8), linkText.implicitWidth + Theme.px(20))
                height: Theme.px(24); radius: Theme.px(6)
                color: Theme.bgRaised
                border.width: Theme.px(1); border.color: Theme.border
                Text {
                    id: linkText
                    x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - Theme.px(20)
                    elide: Text.ElideMiddle
                    text: bodyText.hoveredLink.replace(/^mailto:/, "")
                    color: Theme.accent; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }

            // ───── compose ─────
            Item {
                id: compose
                x: full.paneX; y: Theme.px(40)
                width: parent.width - x - Theme.px(12); height: parent.height - y - Theme.px(10)
                visible: root.composing
                readonly property string cardLayout: "list"     // To, Cc, Subject, the message, its files, Send …

                CardList {
                    id: cHead
                    width: parent.width
                    spacing: Theme.space(1.5)
                    z: 10
                    // Tab: To → Cc (when shown) → Subject → body, Shift+Tab back
                    AddressField { id: toField; width: parent.width; label: Language.t("mail.to_2"); z: Theme.px(3)
                                   next: root.showCc ? ccField.input : subjectField.input }
                    AddressField { id: ccField; width: parent.width; label: Language.t("mail.cc_2"); visible: root.showCc; z: 2
                                   prev: toField.input; next: subjectField.input }
                    MailField { id: subjectField; width: parent.width; label: Language.t("mail.subject"); z: 1
                                prev: root.showCc ? ccField.input : toField.input; next: bodyEdit }
                }
                Rectangle {
                    y: cHead.height + Theme.px(8)
                    width: parent.width; height: parent.height - y - Theme.px(40) - (attachList.visible ? attachList.height + Theme.px(8) : 0)
                    radius: Theme.px(8); color: Theme.bgRaised
                    border.width: Theme.px(1); border.color: bodyEdit.activeFocus ? Theme.accent : Theme.border
                    Flickable {
                        id: bodyFlick
                        anchors.fill: parent; anchors.margins: Theme.space(2)
                        contentHeight: bodyEdit.implicitHeight
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        function ensureVisible(r) {
                            if (contentY >= r.y) contentY = r.y;
                            else if (contentY + height <= r.y + r.height) contentY = r.y + r.height - height;
                        }
                        TextEdit {
                            id: bodyEdit
                            Accessible.name: Language.t("mail.your_message")
                            Accessible.ignored: !visible
                            width: bodyFlick.width
                            wrapMode: TextEdit.Wrap
                            textFormat: TextEdit.PlainText
                            selectByMouse: true
                            color: Theme.text; selectionColor: Theme.bgSelect
                            font.family: Theme.font; font.pixelSize: Theme.fs("body")
                            onCursorRectangleChanged: bodyFlick.ensureVisible(cursorRectangle)
                            Keys.onPressed: e => {
                                if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && (e.modifiers & Qt.ControlModifier)) { root.send(); e.accepted = true }
                                else if (e.key === Qt.Key_Escape) { root.cancelDraft(); e.accepted = true }
                                else if (e.key === Qt.Key_Backtab) { subjectField.input.forceActiveFocus(); e.accepted = true }
                            }
                        }
                    }
                }
                CardFlow {   // the files going with it: name, size, × removes
                    id: attachList
                    anchors.bottom: parent.bottom; anchors.bottomMargin: Theme.space(8)
                    width: parent.width
                    spacing: Theme.space(1.5)
                    visible: root.attachments.length > 0
                    Repeater {
                        model: root.attachments
                        delegate: Rectangle {
                            required property var modelData
                            width: Math.min(Theme.px(260), an.implicitWidth + Theme.px(18) + Theme.px(22)); height: Theme.px(24); radius: Theme.px(6)
                            color: Theme.bgRaised
                            Text {
                                id: an
                                x: Theme.px(9); anchors.verticalCenter: parent.verticalCenter
                                width: parent.width - Theme.px(18) - Theme.px(22); elide: Text.ElideMiddle
                                text: Theme.icon("attachment") + " " + parent.modelData.name + "  " + Mail.size(parent.modelData.size)
                                color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            Text {
                                anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                                anchors.verticalCenter: parent.verticalCenter
                                width: Theme.px(18); horizontalAlignment: Text.AlignHCenter
                                text: "×"
                                color: xm.containsMouse ? Theme.error : Theme.textDim
                                font.family: Theme.font; font.pixelSize: Theme.px(14)
                                MouseArea { id: xm; anchors.fill: parent; anchors.margins: -Theme.space(0.5); hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor; onClicked: root.unattach(parent.parent.modelData.path) }
                            }
                        }
                    }
                }
                CardRow {
                    anchors.bottom: parent.bottom
                    Btn { label: root.sending ? Language.t("mail.sending") : Theme.icon("send") + "  " + Language.t("mail.send"); accent: true; onClicked: root.send() }
                    Btn { label: Language.t("mail.cancel"); onClicked: root.cancelDraft() }
                    Btn { label: Theme.icon("attachment") + " " + Language.t("mail.attach"); onClicked: root.attach() }
                    Btn { visible: !root.showCc; label: "+ " + Language.t("mail.cc_2"); onClicked: { root.showCc = true; Qt.callLater(() => ccField.input.forceActiveFocus()) } }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        leftPadding: Theme.space(2)
                        text: root.composeError || Language.t("mail.ctrl_enter_sends_esc_cancels")
                        color: root.composeError ? Theme.error : Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                }
            }
        }
    } }
}
