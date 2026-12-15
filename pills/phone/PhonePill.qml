import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
import qs.pills.phone

// PhonePill: the phone through KDE Connect. In the bar: a phone and its battery (dim while it's away).
// Hover: ring it, send it files or what you copied; its SMS: the conversations, one opened with a
// reply field, a new message to a number. Click pins the card; typing pins it and takes the keyboard.
// The work is Phone.qml and scripts/phone.py.
CardPill {
    id: root
    SeenBy { key: "phone"; on: root.seen }     // (its backend polls while one is seen)
    accessibleName: Language.t("phone.phone")      // for screen readers

    // ── settings: defaults in PhoneConfig.json, your own in config.json ──
    property string device: ""              // a KDE Connect device id, "": the first paired phone (Phone.qml reads it: Config.settingsOf)

    // the SMS only while the card is open; let go of them when it closes
    onOpenChanged: if (open) { if (!Phone.reachable && Phone.device) Phone.search(); else Phone.refresh(); Phone.loadThreads() }
                   else { Phone.drop(); newMode = false }
    // it became reachable while the card is open: the SMS now
    Connections { target: Phone; function onReachableChanged() { if (root.open && Phone.reachable) Phone.loadThreads() } }
    property bool newMode: false            // writing a new message (a number and a text)
    function pinForInput() { if (!pinned) { pin(); claimKeyboard() } }

    // back from a conversation / a new message to the list: the card stays open. A moment after the
    // click (the back arrow hides itself; done at once, the click would reach the card's background,
    // which pins / unpins), and the keyboard back to the card (the reply field it was in is gone).
    readonly property bool inside: Phone.thread !== null || newMode
    function back() { Qt.callLater(() => { Phone.closeThread(); root.newMode = false; if (root.pinned) root.takeFocus() }) }
    // a click on the card's background never closes it (a pinned card would unpin there)
    onCardClicked: m => { m.accepted = true; if (!root.pinned) root.pin() }
    // Esc: out of a conversation first, then (from the list) the card closes
    onKeyPressed: e => { if (e.key === Qt.Key_Escape && root.inside) { root.back(); e.accepted = true } }

    function who(t) { return (t.names && t.names.length ? t.names : t.addresses || []).join(", ") }

    // files: the desktop's file chooser (elements/scripts/pickfiles.py, shared with the mail pill)
    Process {
        id: picker
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/pickfiles.py"), "--title", Language.t("phone.send_to_the_phone")]
        stdout: SplitParser { onRead: line => { try { picker.paths.push(JSON.parse(line).path) } catch (e) {} } }
        property var paths: []
        onStarted: paths = []
        onExited: Phone.sendFiles(paths)
    }

    tabInset: Theme.px(10)
    tab: TabRow {
        spacing: Theme.space(1)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("phone")
            color: Phone.reachable ? Theme.text : Theme.textFaint
            icon: true
        }
        Glyph {
            visible: Phone.reachable && Phone.battery >= 0
            anchors.verticalCenter: parent.verticalCenter
            text: Units.percent(Phone.battery) + (Phone.charging ? " ⚡" : "")
            color: Phone.charging ? Theme.success : Phone.battery <= 15 ? Theme.error : Theme.text
        }
    }

    component Field: Rectangle {
        property alias input: ti
        property string placeholder
        signal accepted
        height: Theme.px(30); radius: Theme.px(8)
        color: Theme.bgRaised
        border.width: Theme.px(1); border.color: ti.activeFocus ? Theme.accent : Theme.border
        TextInput {
            id: ti
            Accessible.name: parent.placeholder
            Accessible.ignored: !visible
            x: Theme.px(10); width: parent.width - Theme.px(20)
            anchors.verticalCenter: parent.verticalCenter
            clip: true
            color: Theme.text; selectionColor: Theme.bgSelect; selectByMouse: true
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
            onActiveFocusChanged: if (activeFocus) root.pinForInput()
            Keys.onReturnPressed: parent.accepted()
            Keys.onEnterPressed: parent.accepted()
            Keys.onEscapePressed: { if (root.inside) root.back(); else root.close() }
        }
        Text {
            x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
            visible: ti.text === "" && !ti.preeditText
            text: parent.placeholder
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
        }
        MouseArea { anchors.fill: parent; cursorShape: Qt.IBeamCursor; onClicked: ti.forceActiveFocus() }
    }
    component Small: Text {
        color: Theme.textSoft
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }

    // a panel under the bar, joined to its pill, at its box: not a card out of the box, whose top row
    // would run under the next box (SL) on the bar
    peekStyle: "panel"; fullStyle: "panel"; panelAlign: "box"
    peekWidth: Theme.card("S")
    peekHeight: Theme.px(480)
    peekView: Component { Item {
        id: card
        width: root.peekWidth; height: root.peekHeight
        // the keyboard (elements/CardNavigation.js): placed by hand, top to bottom: KDE Connect, the actions and the
        // SMS heading, then the conversations, one conversation and its reply, or a new message
        readonly property string cardLayout: "list"
        CardHeading { pill: root; text: Phone.name || Language.t("phone.phone") }
        CardHeaderRow {
            pill: root
            IconButton { hint: Language.t("phone.open_kde_connect");   // the KDE Connect app: pairing, its plugins, everything else
                icon: Theme.icon("openExternal"); size: Theme.px(22); iconSize: Theme.px(12); fg: Theme.textDim
                onClicked: { root.dismiss(); Quickshell.execDetached(["kdeconnect-app"]) }
            }
        }

        CardList {
            id: top
            x: Theme.px(16); y: Theme.px(40)
            width: parent.width - Theme.px(32)
            spacing: Theme.space(2)
            Small {
                visible: !Phone.reachable
                width: parent.width; wrapMode: Text.WordWrap
                text: !Phone.device ? Language.t("phone.no_phone_paired_with_kde_connect")
                    : Phone.searching ? Language.t("phone.looking_for_the_phone")
                    : Language.t("phone.the_phone_isn_t_reachable_from")
            }
            ActionButton {
                visible: !Phone.reachable && Phone.device !== "" && !Phone.searching
                label: Theme.icon("refresh") + "  " + Language.t("phone.search_again")
                onClicked: Phone.search()
            }
            CardRow {
                visible: Phone.reachable
                ActionButton { label: Theme.icon("bell") + "  " + Language.t("phone.ring"); onClicked: Phone.ring() }
                ActionButton { label: Theme.icon("attachment") + "  " + Language.t("phone.send_files"); onClicked: { root.dismiss(); picker.running = true } }
                ActionButton { label: Theme.icon("clipboard") + "  " + Language.t("phone.send_clipboard"); onClicked: Phone.sendClipboard() }
            }
            Item {   // the SMS heading: back (in a thread) · title · new
                readonly property string cardLayout: "row"
                visible: Phone.reachable
                width: parent.width; height: Theme.px(24)
                IconButton { hint: Language.t("phone.back");
                    id: backButton
                    visible: Phone.thread !== null || root.newMode
                    anchors.verticalCenter: parent.verticalCenter
                    icon: Theme.icon("chevronLeft"); size: Theme.px(22); iconSize: Theme.px(11); fg: Theme.textDim
                    onClicked: root.back()
                }
                Heading {
                    x: backButton.visible ? backButton.width + Theme.px(6) : 0
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - x - Theme.px(80); elide: Text.ElideRight
                    text: Phone.thread ? root.who(Phone.thread) : root.newMode ? Language.t("phone.new_message") : "SMS"
                }
                ActionButton {
                    visible: Phone.thread === null && !root.newMode
                    anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    label: Theme.icon("compose") + "  " + Language.t("phone.new")
                    onClicked: { root.newMode = true; root.pinForInput() }
                }
            }
        }

        // ── the conversations ──
        ListView {
            id: threadList
            readonly property string cardLayout: "list"     // each conversation a row
            readonly property bool announcePosition: true
            visible: Phone.reachable && Phone.thread === null && !root.newMode
            x: Theme.px(8); y: top.y + top.height + Theme.px(6)
            width: parent.width - Theme.px(16); height: parent.height - y - Theme.px(10)
            clip: true; spacing: Theme.space(0.5)
            boundsBehavior: Flickable.StopAtBounds
            model: Phone.threads
            delegate: Rectangle {
                id: trow
                required property var modelData
                width: threadList.width; height: Theme.px(44); radius: Theme.px(8)
                color: tma.containsMouse ? Theme.bgRaised : "transparent"
                Rectangle {   // unread
                    visible: !trow.modelData.read && !trow.modelData.sent
                    x: Theme.px(4); anchors.verticalCenter: parent.verticalCenter
                    width: Theme.px(6); height: Theme.px(6); radius: Theme.px(3); color: Theme.accent
                }
                Text {
                    x: Theme.px(14); y: Theme.px(5); width: parent.width - x - Theme.px(60); elide: Text.ElideRight
                    text: root.who(trow.modelData)
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: !trow.modelData.read && !trow.modelData.sent
                }
                Small { anchors.right: parent.right; anchors.rightMargin: Theme.space(2); y: Theme.px(6); text: DateTime.when(trow.modelData.date, root.dateTime); color: Theme.textFaint }
                Small {
                    x: Theme.px(14); y: Theme.px(23); width: parent.width - x - Theme.px(8); elide: Text.ElideRight
                    text: (trow.modelData.sent ? Language.t("phone.you") : "") + trow.modelData.body.replace(/\s+/g, " ")
                    color: Theme.textDim
                }
                RowArea { id: tma; onClicked: { root.pin(); Phone.openThread(trow.modelData) } }
            }
            Small {
                anchors.centerIn: parent
                visible: Phone.threads.length === 0
                text: Phone.threadsLoading ? Language.t("phone.loading") : Phone.smsError || Language.t("phone.no_messages")
                color: Theme.textFaint
            }
        }

        // ── one conversation ──
        ListView {
            id: messages
            readonly property string cardLayout: "list"
            visible: Phone.reachable && Phone.thread !== null
            x: Theme.px(12); y: top.y + top.height + Theme.px(6)
            width: parent.width - Theme.px(24); height: parent.height - y - replyField.height - Theme.px(22)
            clip: true; spacing: Theme.space(1.5)
            boundsBehavior: Flickable.StopAtBounds
            model: Phone.thread ? Phone.thread.messages : []
            onCountChanged: positionViewAtEnd()
            delegate: Item {
                id: bubble
                required property var modelData
                width: messages.width; height: box.height + Theme.px(14)
                Rectangle {
                    id: box
                    anchors.right: bubble.modelData.sent ? parent.right : undefined
                    width: Math.min(messages.width * 0.8, body.implicitWidth + Theme.px(20))
                    height: body.implicitHeight + Theme.px(14); radius: Theme.px(10)
                    color: bubble.modelData.sent ? Theme.accent : Theme.bgRaised
                    Text {
                        id: body
                        x: Theme.px(10); y: Theme.px(7); width: Math.min(messages.width * 0.8 - Theme.px(20), implicitWidth)
                        wrapMode: Text.Wrap
                        text: bubble.modelData.body + (bubble.modelData.attachments ? "  " + Theme.icon("attachment") : "")
                        color: bubble.modelData.sent ? Theme.textOnAccent : Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                }
                Small {
                    anchors.right: bubble.modelData.sent ? parent.right : undefined
                    y: box.height + 1
                    text: DateTime.when(bubble.modelData.date, root.dateTime)
                    color: Theme.textFaint; font.pixelSize: Theme.px(9)
                }
            }
            Small {
                anchors.centerIn: parent
                visible: Phone.threadLoading && messages.count === 0
                text: Language.t("phone.loading"); color: Theme.textFaint
            }
        }
        Field {
            id: replyField
            visible: Phone.reachable && Phone.thread !== null
            x: Theme.px(12); width: parent.width - Theme.px(24)
            anchors.bottom: parent.bottom; anchors.bottomMargin: Theme.space(3)
            placeholder: Language.t("phone.reply_enter_sends")
            onAccepted: { const t = input.text; input.text = ""; Phone.reply(t) }
            // each conversation its own words: what's begun waits for that one, and what couldn't be
            // sent is back (not over what's been written since)
            readonly property string of: Phone.thread ? String(Phone.thread.id) : ""
            property string was: ""
            function fill() { if (of && input.text === "") input.text = Phone.takeDraft(of)?.text ?? "" }
            onOfChanged: {
                if (was) Phone.keepDraft(was, { text: input.text });
                was = of;
                input.text = "";
                fill();
            }
            Component.onCompleted: { was = of; fill() }
            Connections { target: Phone; function onDraftsChanged() { Qt.callLater(replyField.fill) } }
        }

        // ── a new message ──
        CardList {
            visible: Phone.reachable && root.newMode
            x: Theme.px(12); y: top.y + top.height + Theme.px(10)
            width: parent.width - Theme.px(24)
            spacing: Theme.space(2)
            // (one that couldn't be sent, back)
            onVisibleChanged: {
                const d = visible && !textField.input.text && !numberField.input.text ? Phone.takeDraft("new") : null;
                if (d) { numberField.input.text = d.number; textField.input.text = d.text }
            }
            Field { id: numberField; width: parent.width; placeholder: Language.t("phone.number_e_g_46_70_123") }
            Field {
                id: textField
                width: parent.width; placeholder: Language.t("phone.message_enter_sends")
                onAccepted: {
                    Phone.send(numberField.input.text, input.text);
                    input.text = ""; numberField.input.text = ""; root.newMode = false;
                }
            }
        }
    } }
}
