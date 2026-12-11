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
    accessibleName: Language.t("notification.notifications")      // for screen readers
    // its count, and those a mode holds back (the dot)
    accessibleValue: (Notifs.otherDaemon ? Language.t("notification.the_bell_gets_none") + ", " : "")
                     + String(root.count) + (Notifs.heldCount > 0 ? ", " + Language.t("notification.notifications_held_until_the_mode_ends", { count: Notifs.heldCount }) : "")

    // ── settings: defaults in NotificationConfig.json, your own in config.json ──
    property real popupSeconds: 6
    property bool announce: true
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
            const body = Accessibility.clean(String(n.body ?? "").replace(/<[^>]*>/g, ""));
            const t = Language.t("notification.notification_from", { clean: Accessibility.clean(n.appName) || "?", clean2: Accessibility.clean(n.summary) }) + (body ? ". " + body : "");
            root.Accessible.announce(t, n.urgency === NotificationUrgency.Critical ? Accessible.Assertive : Accessible.Polite);
        }
    }
    // a mode ended with notifications it kept back: how many (once, on the focused monitor)
    Connections {
        target: Notifs
        function onReleased(count, mode) {
            if (!Notifs.announce || !root.here) return;
            root.Accessible.announce(Language.t("notification.notifications_came_during", { count: count, mode: mode }), Accessible.Polite);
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
    // (only the streams at the bell: the others show in windows of their own, NotifStreams.qml)
    readonly property bool showToasts: !(window?.anyCardOpen ?? false) && Notifs.bellPopups.length > 0
                                       && window?.screen?.name === Notifs.popupScreen

    readonly property int count: Notifs.count
    // the backend shows a stream's popups here while a bell is on this monitor (Notifs.bells)
    readonly property string screenName: window?.screen?.name ?? ""
    Component.onCompleted: Notifs.addBell(root)
    Component.onDestruction: Notifs.removeBell(root)

    readonly property int cardWidth: Theme.card("S")
    readonly property int listMax: Theme.px(600)
    readonly property int cardHeight: Theme.px(36) + Math.min(listMax, Math.max(Theme.px(40), peek ? peek.listHeight : 0)) + Theme.px(12)
                                      + (peek ? peek.noteHeight : 0)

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

    tab: TabRow {
        id: pillRow
        spacing: Theme.space(1.5)
        Glyph {
            id: bell
            anchors.verticalCenter: parent.verticalCenter
            // another program gets the notifications (Notifs.otherDaemon): a warning, the card says why
            text: Notifs.otherDaemon ? Theme.icon("warning") : Notifs.dnd ? Theme.icon("bellOff") : root.count > 0 ? Theme.icon("bell") : Theme.icon("bellNone")
            color: Notifs.otherDaemon ? Theme.warning : Notifs.dnd ? Theme.text : root.count > 0 ? Theme.warning : Theme.text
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
        readonly property real noteHeight: otherNote.visible ? otherNote.height + Theme.space(1.5) : 0
        width: root.cardWidth; height: root.cardHeight
        // the keyboard (elements/CardNavigation.js): placed by hand: the header's buttons, then the notifications
        readonly property string cardLayout: "list"
        // the heading and the buttons in the card's top row, beside the box's tabs (as Updates)
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("notification.notifications")
        }
        CardHeaderRow {
            id: headerButtons
            pill: root
            spacing: Theme.space(0.5)
            IconButton { hint: Language.t("notification.do_not_disturb"); toggleable: true; isOn: Notifs.dnd
                anchors.verticalCenter: parent.verticalCenter
                icon: Notifs.dnd ? Theme.icon("bellOff") : Theme.icon("bell"); size: Theme.px(22); iconSize: Theme.px(12)
                fg: Notifs.dnd ? Theme.warning : Theme.textDim
                onClicked: Notifs.toggleDnd()
            }
            IconButton { hint: Language.t("notification.clear_all")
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

            // another program gets the notifications: what to do (uninstall it, or this pill off)
            Column {
                id: otherNote
                visible: Notifs.otherDaemon !== ""
                width: parent.width
                spacing: Theme.space(1)
                Text {      // a stop of its own, so it's read too
                    readonly property bool navStop: visible
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    Accessible.ignored: !visible
                    width: parent.width
                    wrapMode: Text.Wrap
                    text: Language.t("notification.other_daemon", { name: Notifs.otherDaemon })
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                TextButton {
                    text: Language.t("notification.take_the_pill_off")
                    fg: Theme.warning
                    onClicked: { root.close(); Notifs.takePillOff() }
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Button
                    Accessible.name: text
                    Accessible.onPressAction: clicked()
                }
            }
            Text {
                visible: root.count === 0 && !otherNote.visible
                y: Theme.px(12)
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: Language.t("notification.no_notifications")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            ListView {
                id: list
                y: otherNote.visible ? otherNote.height + Theme.space(1.5) : 0
                height: Math.min(root.listMax, contentHeight)
                readonly property string cardLayout: "list"     // each notification a row
                readonly property bool announcePosition: true
                width: parent.width
                clip: true
                spacing: Theme.space(1.5)
                boundsBehavior: Flickable.StopAtBounds
                model: root.open ? Notifs.list : []
                // one notification (NotifCard.qml, by its path: Notifs.cardPath)
                delegate: Loader {
                    id: row
                    required property var modelData
                    width: list.width
                    Component.onCompleted: setSource(Notifs.cardPath, { n: row.modelData })
                    onLoaded: item.replyStarted.connect(root.pinIfOpen)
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
            model: ScriptModel { values: !root.showToasts ? [] : root.flipped ? Notifs.bellPopups.slice().reverse() : Notifs.bellPopups }
            delegate: Loader {
                id: toast
                required property var modelData
                width: Theme.px(380)
                Component.onCompleted: setSource(Notifs.cardPath, { floating: true, n: toast.modelData })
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
        Accessible.name: Language.t("notification.more_notifications", { count: Notifs.more })
        Accessible.ignored: !visible
        Accessible.onPressAction: root.pin()
    }
}
