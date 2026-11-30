import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Notifications
import Quickshell.Widgets
import qs.elements
import qs.pills.notification

// Notifications as a pill for any PillBox (Notifs.qml is the daemon).
//   tab    : bell + count (bell off = do not disturb, the tab tinted); middle-click toggles it
//   new    : popup cards under the bell on the focused monitor, ~6 s (hover pauses, critical
//            stays), while no other card is open
//   hover  : every notification, newest first, in the box's card
//   click  : pins it open; click outside / Esc closes
//   on a notification: click = open (default action + focus the app's window),
//                      right/middle click or × = dismiss, buttons = the app's own actions
CardPill {
    id: root
    accessibleName: L.t("Notifications")      // for screen readers
    // its count, and those a mode holds back (the dot)
    accessibleValue: String(root.count) + (Notifs.heldCount > 0 ? ", " + L.n({ one: "%1 notification held until the mode ends", other: "%1 notifications held until the mode ends" }, Notifs.heldCount) : "")

    // ── settings: defaults in NotificationConfig.json, your own in config.json ──
    property real popupSeconds: 6
    property bool announce: true
    onPopupSecondsChanged: Notifs.popupSeconds = Math.max(1, popupSeconds)
    onAnnounceChanged: Notifs.announce = announce
    Component.onCompleted: { Notifs.popupSeconds = Math.max(1, popupSeconds); Notifs.announce = announce }
    peekWidth: cardWidth
    peekHeight: cardHeight
    tabColor: Notifs.dnd ? Theme.muted : "transparent"
    acceptedButtons: Qt.LeftButton | Qt.MiddleButton
    onClicked: m => { if (m.button === Qt.MiddleButton) { Notifs.toggleDnd(); m.accepted = true } }

    // a reply box is open on this monitor (in the card or in a popup): keep the keyboard
    readonly property bool replyHere: Notifs.replying !== null && (open || showToasts)
    needsKeyboard: replyHere
    keepGrab: replyHere
    // a new popup, said to a screen reader (critical ones at once, the others when it's free), on the
    // monitor it shows on: who, the title, the text without its markup
    Connections {
        target: Notifs
        function onArrived(n) {
            if (!Notifs.announce || root.window?.screen?.name !== Notifs.popupScreen) return;
            const body = A11y.clean(String(n.body ?? "").replace(/<[^>]*>/g, ""));
            const t = L.t("Notification from %1: %2", A11y.clean(n.appName) || "?", A11y.clean(n.summary)) + (body ? ". " + body : "");
            root.Accessible.announce(t, n.urgency === NotificationUrgency.Critical ? Accessible.Assertive : Accessible.Polite);
        }
    }
    // a mode ended with notifications it kept back: how many (once, on the focused monitor)
    Connections {
        target: Notifs
        function onReleased(count, mode) {
            if (!Notifs.announce || !root.here) return;
            root.Accessible.announce(L.n({ one: "%1 notification came during %2", other: "%1 notifications came during %2" }, count, mode), Accessible.Polite);
        }
    }
    // the click on Reply came while the bar didn't have the keyboard: take it, so typing goes in at once
    onReplyHereChanged: if (replyHere) claimKeyboard()
    onGrabCleared: Notifs.replying = null
    function pinIfOpen() { if (open) popover.pin() }
    Connections {
        target: Notifs
        function onOpenRequested() {
            if (!root.here) return;
            if (root.pinned) root.close(); else root.pin();
        }
    }
    // popups wait while any card on the bar is open (Bar.qml's anyCardOpen)
    readonly property bool showToasts: !(window?.anyCardOpen ?? false) && Notifs.popups.length > 0
                                       && window?.screen?.name === Notifs.popupScreen

    readonly property int count: Notifs.count

    SystemClock { id: clock; precision: SystemClock.Minutes }
    function ago(n) {
        const t = Notifs.timeOf(n), mins = Math.floor((clock.date.getTime() - t) / 60000);
        if (mins < 1) return L.t("now");
        if (mins < 60) return L.t("%1 min", mins);
        const d = new Date(t);
        return L.locale.toString(d, new Date().toDateString() === d.toDateString() ? DateTime.timeFormat(root.dateTime) : "d MMM " + DateTime.timeFormat(root.dateTime));
    }

    readonly property int cardWidth: Theme.card("S")
    readonly property int listMax: Theme.px(600)
    readonly property int cardHeight: Theme.px(36) + Math.min(listMax, Math.max(Theme.px(40), peek ? peek.listHeight : 0)) + Theme.px(12)

    // ── one notification ──
    component NotifCard: Rectangle {
        id: nc
        property var n
        property bool floating: false        // popup: own border, a little more contrast
        readonly property bool critical: n?.urgency === NotificationUrgency.Critical
        readonly property var extra: (n?.actions ?? []).filter(a => a.identifier !== "default" && a.text !== "")
        readonly property bool canReply: n ? Notifs.canReply(n) : false
        readonly property bool replying: n !== null && n !== undefined && Notifs.replying === n
        onReplyingChanged: if (replying) Qt.callLater(() => replyInput.forceActiveFocus())
        readonly property string icon: n ? Notifs.iconFor(n) : ""
        readonly property string image: n ? Notifs.imageFor(n) : ""
        readonly property bool hasImage: image !== "" && picImg.status !== Image.Error
        readonly property alias hovered: ncHover.hovered
        height: Math.max(Theme.px(56), (replyBox.visible ? replyBox.y + replyBox.height
                                             : actionRow.visible ? actionRow.y + actionRow.height : body.y + body.height) + Theme.px(10))
        radius: Theme.px(10)
        color: ncm.containsMouse ? Theme.bgHigh : floating ? Theme.bg : Theme.bgRaised
        border.width: floating ? 1 : 0
        border.color: critical ? Theme.error : Theme.border
        Behavior on color { ColorAnimation { duration: Theme.ms(100) } }
        HoverHandler { id: ncHover }

        MouseArea {
            id: ncm
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            cursorShape: Qt.PointingHandCursor
            onClicked: m => { if ((m?.button ?? Qt.LeftButton) === Qt.LeftButton) Notifs.activate(nc.n); else Notifs.dismiss(nc.n) }   // no m: the keyboard (Bar.qml)
        }
        Rectangle {   // urgency stripe
            visible: nc.critical
            x: 0; y: Theme.px(10); width: Theme.px(3); height: parent.height - Theme.px(20); radius: Theme.px(2)
            color: Theme.error
        }

        // picture: the notification's own image (avatar, cover) → app icon → bell
        ClippingRectangle {
            id: pic
            x: Theme.px(12); y: Theme.px(12)
            width: Theme.px(36); height: Theme.px(36)
            radius: nc.hasImage ? Theme.px(18) : Theme.px(8)
            color: nc.hasImage || iconImg.status === Image.Ready ? "transparent" : Theme.bgHigh
            Image {
                id: picImg
                anchors.fill: parent
                visible: nc.hasImage
                source: nc.image
                fillMode: Image.PreserveAspectCrop
                sourceSize: Qt.size(72, 72)
                asynchronous: true
            }
            IconImage {
                id: iconImg
                visible: !nc.hasImage && nc.icon !== ""
                anchors.fill: parent
                source: nc.icon
                asynchronous: true
            }
            Text {
                visible: !nc.hasImage && (nc.icon === "" || iconImg.status !== Image.Ready)
                anchors.centerIn: parent
                text: Theme.icon("bell")
                color: Theme.textDim
                font.family: Theme.font; font.pixelSize: Theme.fs("title")
            }
        }
        // small app icon on the avatar's corner
        IconImage {
            visible: nc.hasImage && nc.icon !== "" && nc.icon !== nc.image
            x: pic.x + pic.width - Theme.px(12); y: pic.y + pic.height - Theme.px(12)
            width: Theme.px(16); height: Theme.px(16)
            source: visible ? nc.icon : ""
            asynchronous: true
        }

        Text {
            id: appLine
            x: Theme.px(60); y: Theme.px(10)
            width: parent.width - x - Theme.px(40) - timeText.implicitWidth
            elide: Text.ElideRight
            text: nc.n?.appName || "?"
            color: Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
        }
        Text {
            id: timeText
            visible: !closeBtn.visible
            anchors.right: parent.right; anchors.rightMargin: Theme.space(3)
            y: Theme.px(10)
            text: root.ago(nc.n)
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
        }
        Rectangle {   // ×
            id: closeBtn
            visible: nc.hovered
            anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
            y: Theme.px(5)
            width: Theme.px(22); height: Theme.px(22); radius: Theme.px(11)
            color: cbm.containsMouse ? Theme.border : "transparent"
            Text {
                anchors.centerIn: parent
                text: Theme.icon("dismiss")
                color: cbm.containsMouse ? Theme.error : Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
            }
            MouseArea { id: cbm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: Notifs.dismiss(nc.n) }
        }
        Text {
            id: summary
            x: Theme.px(60); y: Theme.px(25)
            width: parent.width - x - Theme.px(14)
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: nc.n?.summary ?? ""
            color: nc.critical ? Theme.error : Theme.text
            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
        }
        Text {
            id: body
            x: Theme.px(60); y: summary.y + summary.height + Theme.px(3)
            width: parent.width - x - Theme.px(14)
            height: text === "" ? 0 : implicitHeight
            wrapMode: Text.Wrap
            maximumLineCount: nc.floating ? 3 : 5
            elide: Text.ElideRight
            textFormat: Text.StyledText
            text: (nc.n?.body ?? "").replace(/\n/g, "<br>")
            color: Theme.textSoft
            linkColor: Theme.accent
            onLinkActivated: url => Qt.openUrlExternally(url)
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        Flow {
            id: actionRow
            visible: (nc.extra.length > 0 || nc.canReply) && !nc.replying
            x: Theme.px(60); y: body.y + body.height + Theme.px(8)
            width: parent.width - x - Theme.px(14)
            spacing: Theme.space(1.5)
            ActionButton {   // quick reply (native inline reply, or pasted into the app)
                visible: nc.canReply
                label: Theme.icon("reply") + "  " + L.t("Reply")
                accent: true
                onClicked: { root.pinIfOpen(); Notifs.replying = nc.n }
            }
            ActionButton {   // open the app on the conversation
                visible: nc.canReply
                label: Theme.icon("openExternal") + "  " + L.t("Open")
                onClicked: Notifs.activate(nc.n)
            }
            Repeater {
                model: nc.extra
                delegate: ActionButton {
                    required property var modelData
                    label: modelData.text
                    onClicked: Notifs.invoke(nc.n, modelData)
                }
            }
        }
        // reply box: Enter sends, Esc cancels
        Rectangle {
            id: replyBox
            visible: nc.replying
            x: Theme.px(60); y: body.y + body.height + Theme.px(8)
            width: parent.width - x - Theme.px(14)
            height: Theme.px(32); radius: Theme.px(8)
            color: Theme.bgRaised
            border.width: Theme.px(1)
            border.color: replyInput.activeFocus ? Theme.accent : Theme.border
            TextInput {
                id: replyInput
                Accessible.name: nc.n?.inlineReplyPlaceholder || L.t("Reply to %1…", nc.n?.summary ?? "")
                Accessible.ignored: !visible
                x: Theme.px(10)
                width: parent.width - Theme.px(20) - sendHint.width
                anchors.verticalCenter: parent.verticalCenter
                clip: true
                color: Theme.text
                selectionColor: Theme.bgSelect
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
                onAccepted: { Notifs.reply(nc.n, text); text = ""; Notifs.replying = null }
                Keys.onEscapePressed: { text = ""; Notifs.replying = null }
            }
            Text {
                x: Theme.px(10)
                anchors.verticalCenter: parent.verticalCenter
                visible: replyInput.text === "" && !replyInput.preeditText
                text: nc.n?.inlineReplyPlaceholder || L.t("Reply to %1…", nc.n?.summary ?? "")
                width: replyInput.width; elide: Text.ElideRight
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Text {
                id: sendHint
                anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                anchors.verticalCenter: parent.verticalCenter
                text: Theme.icon("send")
                color: replyInput.text === "" ? Theme.textFaint : Theme.accent
                font.family: Theme.font; font.pixelSize: Theme.px(14)
                MouseArea { anchors.fill: parent; anchors.margins: -Theme.space(1.5); cursorShape: Qt.PointingHandCursor; onClicked: replyInput.accepted() }
            }
        }
    }

    component TextButton: Rectangle {
        id: tb
        property alias text: tbt.text
        property color fg: Theme.textSoft
        signal clicked
        width: tbt.implicitWidth + Theme.px(16); height: Theme.px(22); radius: Theme.px(6)
        color: tbm.containsMouse ? Theme.bgHigh : "transparent"
        Text {
            id: tbt
            anchors.centerIn: parent
            color: tbm.containsMouse ? Theme.text : tb.fg
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        MouseArea { id: tbm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: tb.clicked() }
    }

    tab: Row {
        id: pillRow
        height: parent.height
        spacing: Theme.space(1.5)
        Glyph {
            id: bell
            anchors.verticalCenter: parent.verticalCenter
            text: Notifs.dnd ? Theme.icon("bellOff") : root.count > 0 ? Theme.icon("bell") : Theme.icon("bellNone")
            color: Notifs.dnd ? Theme.text : root.count > 0 ? Theme.warning : Theme.text
            icon: true
            Rectangle {     // a mode holds notifications back: a dot on the bell (they come when it ends)
                visible: Notifs.heldCount > 0
                width: Theme.px(6); height: width; radius: width / 2
                x: parent.width - width / 2; y: (parent.height - parent.contentHeight) / 2 - height / 3
                color: Theme.accent
                border.width: 1; border.color: Theme.bgSolid
            }
        }
        Glyph {
            visible: root.count > 0
            anchors.verticalCenter: parent.verticalCenter
            text: root.count
            color: Theme.text
        }
    }

    peekView: Component { Item {
        readonly property real listHeight: list.contentHeight     // (the pill's size from it)
        width: root.cardWidth; height: root.cardHeight
        // the keyboard (elements/CardNav.js): placed by hand: the header's buttons, then the notifications
        readonly property string cardLayout: "list"
        // the heading and the buttons in the card's top row, beside the box's tabs (as Updates)
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: L.t("Notifications")
        }
        CardHeaderRow {
            id: headerButtons
            pill: root
            spacing: Theme.space(0.5)
            IconButton { hint: L.t("Do not disturb"); toggleable: true; isOn: Notifs.dnd
                anchors.verticalCenter: parent.verticalCenter
                icon: Notifs.dnd ? Theme.icon("bellOff") : Theme.icon("bell"); size: Theme.px(22); iconSize: Theme.px(12)
                fg: Notifs.dnd ? Theme.warning : Theme.textDim
                onClicked: Notifs.toggleDnd()
            }
            IconButton { hint: L.t("Clear all")
                visible: root.count > 0
                anchors.verticalCenter: parent.verticalCenter
                icon: Theme.icon("trash"); size: Theme.px(22); iconSize: Theme.px(12); fg: Theme.textDim
                onClicked: Notifs.clearAll()
            }
        }
        Item {
            id: content
            x: Theme.px(12); y: Theme.px(36)
            width: root.cardWidth - Theme.px(24)
            height: root.cardHeight - y - Theme.px(12)

            Text {
                visible: root.count === 0
                y: Theme.px(12)
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: L.t("No notifications")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            ListView {
                id: list
                readonly property string cardLayout: "list"     // each notification a row
                readonly property bool announcePosition: true
                width: parent.width
                height: Math.min(root.listMax, contentHeight)
                clip: true
                spacing: Theme.space(1.5)
                boundsBehavior: Flickable.StopAtBounds
                model: root.open ? Notifs.list : []
                delegate: NotifCard {
                    required property var modelData
                    width: list.width
                    n: modelData
                }
                add: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Theme.ms(150) } }
                displaced: Transition { NumberAnimation { property: "y"; duration: Theme.ms(150); easing.type: Easing.OutCubic } }
            }
        }
    } }

    // ── popups under the bell ──
    popup: Column {
        id: toastCol
        width: root.showToasts ? Theme.px(380) : 0
        height: root.showToasts ? implicitHeight : 0
        spacing: Theme.space(1.5)
        StackEdge { visible: root.flipped && Notifs.more > 0; under: false }
        Repeater {
            // the newest nearest the bar: last in the column on a bottom bar
            // (a ScriptModel keeps the cards that stay, and their timers: a plain list made them anew
            // at every change, and each new one restarted the others' time)
            model: ScriptModel { values: !root.showToasts ? [] : root.flipped ? Notifs.popups.slice().reverse() : Notifs.popups }
            delegate: NotifCard {
                id: toast
                required property var modelData
                n: modelData
                floating: true
                width: Theme.px(380)
                // the pill's popupSeconds (the next waiting one comes when it goes)
                readonly property real secs: Notifs.popupSeconds
                Timer {
                    interval: toast.secs * 1000
                    running: !toast.critical && !toast.hovered && !toast.replying
                    onTriggered: Notifs.unpop(toast.n)
                }
                opacity: 0
                Component.onCompleted: opacity = 1
                Behavior on opacity { NumberAnimation { duration: Theme.ms(160) } }
            }
        }
        StackEdge { visible: !root.flipped && Notifs.more > 0; under: true }
    }

    // more than the popups show (waiting, or a mode's in the bell): the edges of the cards behind
    // the last one, tucked under it, and "+N" on them; a click opens the bell's list
    component StackEdge: Item {
        id: edge
        property bool under: true           // below the popups (top bar), else above them
        width: Theme.px(380); height: Theme.px(16)
        z: -1                               // behind the card it's tucked under
        readonly property real tuck: Theme.space(1.5) + Theme.px(8)    // into the gap and under the card
        Repeater {
            model: 2
            Rectangle {     // two card edges, each a little narrower and further out
                required property int index
                x: Theme.px(10) * (index + 1); width: edge.width - 2 * x
                height: Theme.px(12)
                y: edge.under ? -edge.tuck + Theme.px(5) * (index + 1) : edge.height + edge.tuck - height - Theme.px(5) * (index + 1)
                radius: Theme.px(6)
                color: Theme.bg
                border.width: 1; border.color: Theme.border
                opacity: 0.95 - 0.25 * index
                z: -index
            }
        }
        Rectangle {         // the number: how many more
            anchors.horizontalCenter: parent.horizontalCenter
            y: edge.under ? Theme.px(4) : edge.height - height - Theme.px(4)
            height: Theme.px(18); width: moreText.implicitWidth + Theme.px(14); radius: height / 2
            color: edgeMouse.containsMouse ? Theme.bgHigh : Theme.bgRaised
            border.width: 1; border.color: Theme.border
            Text {
                id: moreText
                anchors.centerIn: parent
                text: "+" + Notifs.more
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
            }
        }
        MouseArea {
            id: edgeMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.pin()
        }
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: L.n({ one: "%1 more notification", other: "%1 more notifications" }, Notifs.more)
        Accessible.ignored: !visible
        Accessible.onPressAction: root.pin()
    }
}
