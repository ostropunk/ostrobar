import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Notifications
import Quickshell.Widgets
import qs.elements
import qs.pills.notification

// One notification: who, when, the title and text, a picture, its buttons, a reply box. In the bell's
// list, as a popup under the bell (NotificationPill.qml), and in a stream's own window placed on the
// screen (NotifStreams.qml). Loaded by its path where it's used (Loader, `Notifs.cardPath`): a new
// file a changed one names can break a hot reload in the middle of an update (docs/developing.md).
Rectangle {
    id: nc
    property var n
    property bool floating: false        // popup: own border, a little more contrast
    signal replyStarted                  // Reply clicked (the bell's card stays open: pinned)
    // a popup goes after the pill's popupSeconds (the next waiting one comes); hovered, replying
    // or critical, it stays
    Timer {
        interval: Notifs.popupSeconds * 1000
        running: nc.floating && !nc.critical && !nc.hovered && !nc.replying
        onTriggered: Notifs.unpop(nc.n)
    }
    opacity: floating ? 0 : 1
    Component.onCompleted: {
        if (!floating) return;
        opacity = 1;
        // no bell to say it (the pill on no bar; NotificationPill.qml says it otherwise): the popup does
        if (!Notifs.announce || Notifs.bellThere || !n) return;
        const body = Accessibility.clean(String(n.body ?? "").replace(/<[^>]*>/g, ""));
        Accessible.announce(Language.t("notification.notification_from", { clean: Accessibility.clean(n.appName) || "?", clean2: Accessibility.clean(n.summary) }) + (body ? ". " + body : ""),
                            critical ? Accessible.Assertive : Accessible.Polite);
    }
    Behavior on opacity { enabled: nc.floating; NumberAnimation { duration: Theme.ms(160) } }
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
        // and the apps whose same news was folded into it (Notifs.qml "shown elsewhere, or twice")
        readonly property var also: nc.n ? (Notifs.alsoFrom[nc.n.id] ?? []) : []
        text: (nc.n?.appName || "?") + (also.length ? "  ·  " + Language.t("notification.also_from", { also: also.join(", ") }) : "")
        color: Theme.textDim
        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
    }
    Text {
        id: timeText
        visible: !closeBtn.visible
        anchors.right: parent.right; anchors.rightMargin: Theme.space(3)
        y: Theme.px(10)
        text: Notifs.ago(nc.n)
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
            label: Theme.icon("reply") + "  " + Language.t("notification.reply")
            accent: true
            onClicked: { nc.replyStarted(); Notifs.replying = nc.n }
        }
        ActionButton {   // open the app on the conversation
            visible: nc.canReply
            label: Theme.icon("openExternal") + "  " + Language.t("notification.open")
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
            Accessible.name: nc.n?.inlineReplyPlaceholder || Language.t("notification.reply_to", { n: nc.n?.summary ?? "" })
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
            text: nc.n?.inlineReplyPlaceholder || Language.t("notification.reply_to", { n: nc.n?.summary ?? "" })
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
