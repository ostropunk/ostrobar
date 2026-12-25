// ostrobar's login screen, a theme for SDDM with Qt 6. It looks like the bar. At the top there is a row of boxes with the name
// of the computer, the date and time, and buttons to suspend, restart and shut down. In the middle there is a card with the
// user, the password and the session.
//
// The colours, the font, the corners, the wallpaper and the texts come from theme.conf, and from theme.conf.user, which the bar
// writes each time its theme changes, while "sddm" is on in "themeApps" in its config.
//
// Type the password and press Enter to log in. Tab moves between the user, the password, the button, the keyboard layout and
// the session. ← and → choose another user or session, and Esc clears the password.
import QtQuick
import QtQuick.Effects

Rectangle {
    id: root
    width: 1280; height: 800

    // ── the theme (theme.conf, theme.conf.user) ──
    function c(key, fallback) { const v = config[key]; return v !== undefined && String(v) !== "" ? String(v) : fallback }
    readonly property color bg: c("bg", "#2d353b")
    readonly property color bgRaised: c("bgRaised", "#343f44")
    readonly property color bgHigh: c("bgHigh", "#3d484d")
    readonly property color border: c("border", "#475258")
    readonly property color text: c("text", "#d3c6aa")
    readonly property color textDim: c("textDim", "#9da9a0")
    readonly property color accent: c("accent", "#a7c080")
    readonly property color textOnAccent: c("textOnAccent", "#2d353b")
    readonly property color error: c("error", "#e67e80")
    readonly property color warning: c("warning", "#dbbc7f")
    readonly property string fontName: c("font", "sans-serif")
    readonly property int boxRadius: Number(c("radius", "5"))
    readonly property int cardRadius: Number(c("cardRadius", "12"))
    readonly property var loc: Qt.locale(c("locale", ""))
    // How transparent the boxes and the card are over a wallpaper. It is the bar's "opacity", in "look".
    readonly property bool onPicture: c("background", "") !== ""
    readonly property real boxOpacity: onPicture ? Math.max(0.3, Math.min(1, Number(c("opacity", "1")))) : 1
    function see(col) { return Qt.rgba(col.r, col.g, col.b, boxOpacity) }
    // What is behind the boxes. Without a wallpaper, it is a bit darker than they are, so that the boxes and the card can be
    // seen clearly.
    color: c("background", "") ? bg : Qt.darker(bg, 1.35)

    Image {
        anchors.fill: parent
        source: root.c("background", "") ? "file://" + root.c("background", "") : ""
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        visible: status === Image.Ready
    }

    // ── users and sessions ──
    // Only a view can read the rows of SDDM's models, so they are copied to these lists.
    property var users: []          // [{ name, realName }]
    property var sessions: []       // [name]
    property int userIndex: Math.max(0, userModel.lastIndex)
    property int sessionIndex: Math.max(0, sessionModel.lastIndex)
    Repeater {
        model: userModel
        delegate: Item {
            required property int index
            required property string name
            required property string realName
            required property string icon
            Component.onCompleted: { const u = root.users.slice(); u[index] = { name: name, realName: realName, icon: icon }; root.users = u }
        }
    }
    Repeater {
        model: sessionModel
        delegate: Item {
            required property int index
            required property string name
            Component.onCompleted: { const s = root.sessions.slice(); s[index] = name; root.sessions = s }
        }
    }
    readonly property var user: users[userIndex] ?? { name: userModel.lastUser, realName: "" }

    property string message: ""
    function login() {
        if (!user.name) return;
        message = "";
        sddm.login(user.name, password.text, sessionIndex);
    }
    Connections {
        target: sddm
        function onLoginFailed() { root.message = root.c("textFailed", "Wrong password"); password.text = ""; password.forceActiveFocus() }
    }

    // ── a box like those on the bar, and a button in it ──
    component Box: Rectangle {
        color: root.see(root.bg)
        radius: root.boxRadius
        height: 28
    }
    component Label: Text {
        color: root.text
        font.family: root.fontName; font.pixelSize: 14
        verticalAlignment: Text.AlignVCenter
    }
    component Button: Box {
        id: btn
        property string icon
        property string label
        signal clicked
        width: row.implicitWidth + 20
        color: ma.containsMouse || activeFocus ? root.bgHigh : root.see(root.bg)
        border.width: activeFocus ? 2 : 0; border.color: root.accent
        activeFocusOnTab: true
        Keys.onReturnPressed: clicked()
        Keys.onSpacePressed: clicked()
        Row {
            id: row
            anchors.centerIn: parent
            spacing: 6
            Label { text: btn.icon; color: ma.containsMouse ? root.accent : root.text }
            Label { text: btn.label; visible: btn.label !== "" }
        }
        MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: btn.clicked() }
    }

    // ── the row at the top, like the bar ──
    Item {
        x: 10; y: 5
        width: parent.width - 20; height: 28
        Box {
            width: host.implicitWidth + 24
            Label { id: host; anchors.centerIn: parent; text: "  " + sddm.hostName }
        }
        Box {
            id: clockBox
            anchors.horizontalCenter: parent.horizontalCenter
            width: clock.implicitWidth + 24
            Label { id: clock; anchors.centerIn: parent }
            Timer {
                interval: 1000; running: true; repeat: true; triggeredOnStart: true
                onTriggered: {
                    const d = new Date();
                    clock.text = "  " + root.loc.toString(d, root.c("dateFormat", "dddd d MMMM"))
                               + "      " + root.loc.toString(d, root.c("timeFormat", "HH:mm"));
                }
            }
        }
        Row {
            anchors.right: parent.right
            spacing: 4
            Button { icon: ""; label: root.c("textSuspend", "Suspend"); visible: sddm.canSuspend; onClicked: sddm.suspend() }
            Button { icon: ""; label: root.c("textReboot", "Restart"); visible: sddm.canReboot; onClicked: sddm.reboot() }
            Button { icon: ""; label: root.c("textShutdown", "Shut down"); visible: sddm.canPowerOff; onClicked: sddm.powerOff() }
        }
    }

    // ── the card: the user, the password, the session ──
    // Lets the user choose one of several users or sessions, shown as ‹ name ›. Press ← or →, or click on the arrows.
    component Chooser: Rectangle {
        id: ch
        property string value
        property int count: 1
        signal step(int d)
        width: parent.width; height: 36
        radius: root.boxRadius
        color: activeFocus ? root.bgHigh : "transparent"
        activeFocusOnTab: count > 1
        Keys.onLeftPressed: step(-1)
        Keys.onRightPressed: step(1)
        Label { anchors.left: parent.left; anchors.leftMargin: 10; anchors.verticalCenter: parent.verticalCenter
                text: ""; visible: ch.count > 1; color: lm.containsMouse ? root.accent : root.textDim
                MouseArea { id: lm; anchors.fill: parent; anchors.margins: -8; hoverEnabled: true; onClicked: ch.step(-1) } }
        Label { anchors.centerIn: parent; text: ch.value; font.pixelSize: 16; font.bold: true }
        Label { anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter
                text: ""; visible: ch.count > 1; color: rm.containsMouse ? root.accent : root.textDim
                MouseArea { id: rm; anchors.fill: parent; anchors.margins: -8; hoverEnabled: true; onClicked: ch.step(1) } }
    }

    Text {   // The welcome text, from "loginScreenTexts": { "welcome": … } in config.json. With "", there is none.
        visible: primaryScreen && text !== ""
        anchors.bottom: card.top; anchors.bottomMargin: 28
        anchors.horizontalCenter: card.horizontalCenter
        width: Math.min(parent.width - 80, 900)
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: root.c("welcome", "")
        color: root.text
        font.family: root.fontName; font.pixelSize: 34; font.bold: true
        style: Text.Raised; styleColor: Qt.darker(root.bg, 1.6)     // Makes the text readable on any wallpaper.
    }

    Rectangle {
        id: card
        visible: primaryScreen
        anchors.centerIn: parent
        width: 380
        height: column.implicitHeight + 48
        radius: root.cardRadius
        color: root.see(root.bg)
        border.width: 1; border.color: root.border
        Column {
            id: column
            x: 24; y: 24
            width: parent.width - 48
            spacing: 14

            Item {   // The user's picture. Without one, it is an icon of a person on the accent colour.
                width: parent.width; height: 72
                readonly property string pic: (root.user.icon ?? "").indexOf("/usr/share/sddm/faces/") === 0 ? "" : (root.user.icon ?? "")
                Rectangle {
                    id: avatar
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 72; height: 72; radius: 36
                    color: root.accent
                    Text {
                        anchors.centerIn: parent
                        visible: face.status !== Image.Ready
                        text: "\uf007"            // The icon for a user in the icon font.
                        color: root.textOnAccent
                        font.family: root.fontName; font.pixelSize: 34
                    }
                }
                Image {
                    id: face
                    anchors.fill: avatar
                    source: parent.pic ? "file://" + parent.pic : ""
                    fillMode: Image.PreserveAspectCrop
                    visible: false
                    layer.enabled: true
                }
                MultiEffect {   // Makes the picture round.
                    anchors.fill: avatar
                    source: face
                    visible: face.status === Image.Ready
                    maskEnabled: true
                    maskSource: mask
                }
                Rectangle { id: mask; anchors.fill: avatar; radius: 36; visible: false; layer.enabled: true }
            }
            Chooser {
                value: root.user.realName || root.user.name || ""
                count: root.users.length
                onStep: d => { root.userIndex = (root.userIndex + d + root.users.length) % root.users.length; password.forceActiveFocus() }
            }
            Rectangle {   // The password field.
                width: parent.width; height: 40
                radius: root.boxRadius + 3
                color: root.bgRaised
                border.width: 1; border.color: password.activeFocus ? root.accent : root.border
                TextInput {
                    id: password
                    anchors.fill: parent; anchors.leftMargin: 14; anchors.rightMargin: 14
                    verticalAlignment: TextInput.AlignVCenter
                    echoMode: TextInput.Password
                    passwordCharacter: "•"
                    color: root.text
                    selectionColor: root.accent
                    font.family: root.fontName; font.pixelSize: 15
                    focus: true
                    activeFocusOnTab: true
                    onAccepted: root.login()
                    Keys.onEscapePressed: text = ""
                    onTextEdited: root.message = ""
                }
                Label {
                    anchors.left: parent.left; anchors.leftMargin: 14; anchors.verticalCenter: parent.verticalCenter
                    visible: password.text === ""
                    text: root.c("textPassword", "Password")
                    color: root.textDim
                }
            }
            Label {   // Says that the password was wrong, or that Caps Lock is on.
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                visible: text !== ""
                text: root.message !== "" ? root.message : keyboard.capsLock ? root.c("textCaps", "Caps Lock is on") : ""
                color: root.message !== "" ? root.error : root.warning
                font.pixelSize: 13
            }
            Rectangle {   // The button to log in.
                width: parent.width; height: 40
                radius: root.boxRadius + 3
                color: bm.containsMouse || activeFocus ? Qt.lighter(root.accent, 1.1) : root.accent
                activeFocusOnTab: true
                Keys.onReturnPressed: root.login()
                Keys.onSpacePressed: root.login()
                Label {
                    anchors.centerIn: parent
                    text: root.c("textLogin", "Log in")
                    color: root.textOnAccent
                    font.bold: true
                }
                MouseArea { id: bm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.login() }
            }
            Item {   // The keyboard layout to the left and the session to the right, in small text below the button.
                width: parent.width; height: 16
                visible: root.sessions.length > 0 || layouts.count > 0
                Row {   // The keyboard layout for the password. If there are several, a click or Space changes to the next.
                    id: layouts
                    readonly property int count: keyboard.layouts.length
                    readonly property bool lit: activeFocus || km.containsMouse
                    visible: count > 0
                    spacing: 6
                    activeFocusOnTab: count > 1
                    function next() { if (count > 1) keyboard.currentLayout = (keyboard.currentLayout + 1) % count }
                    Keys.onSpacePressed: next()
                    Keys.onLeftPressed: next()
                    Keys.onRightPressed: next()
                    Label {
                        // This is "layout" in theme.conf.user, or else SDDM's name for the current layout.
                        text: "\uf11c  " + (layouts.count > 1 || root.c("layout", "") === ""
                                            ? (keyboard.layouts[keyboard.currentLayout]?.shortName ?? "") : root.c("layout", ""))
                        font.pixelSize: 12
                        color: layouts.lit ? root.accent : root.textDim
                        MouseArea { id: km; anchors.fill: parent; hoverEnabled: true; cursorShape: layouts.count > 1 ? Qt.PointingHandCursor : Qt.ArrowCursor
                                    onClicked: layouts.next() }
                    }
                }
                Row {
                    id: session
                    anchors.right: parent.right
                    spacing: 6
                    activeFocusOnTab: root.sessions.length > 1
                    readonly property bool lit: activeFocus || sm.containsMouse
                    function step(d) { root.sessionIndex = (root.sessionIndex + d + root.sessions.length) % root.sessions.length }
                    Keys.onLeftPressed: step(-1)
                    Keys.onRightPressed: step(1)
                    Keys.onSpacePressed: step(1)
                    Label { text: "\uf053"; visible: root.sessions.length > 1; font.pixelSize: 10; color: session.lit ? root.accent : root.textDim
                            MouseArea { anchors.fill: parent; anchors.margins: -6; onClicked: session.step(-1) } }
                    Label {
                        text: "\uf108  " + (root.sessions[root.sessionIndex] ?? "")
                        font.pixelSize: 12
                        color: session.lit ? root.accent : root.textDim
                        MouseArea { id: sm; anchors.fill: parent; hoverEnabled: true; cursorShape: root.sessions.length > 1 ? Qt.PointingHandCursor : Qt.ArrowCursor
                                    onClicked: session.step(1) }
                    }
                    Label { text: "\uf054"; visible: root.sessions.length > 1; font.pixelSize: 10; color: session.lit ? root.accent : root.textDim
                            MouseArea { anchors.fill: parent; anchors.margins: -6; onClicked: session.step(1) } }
                }
            }
        }
    }
    Component.onCompleted: password.forceActiveFocus()
}
