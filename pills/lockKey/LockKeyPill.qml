import QtQuick
import qs.elements
import qs.pills.lockKey

// Num Lock or Caps Lock as a small square pill for any PillBox:
//   PillBox { LockKeyPill { key: "num" } LockKeyPill { key: "caps" } }
// It shows the key as what it types, on a keycap (a square around it): "1" for Num Lock, "a" / "A" for
// Caps Lock; while on, it's bright with a tiny lock in its corner, while off faint (the background stays). A click switches it where the bar may press the key
// on the keyboard (LockKeys.canSwitch: the installer's opt-in); elsewhere it only shows the state.
ButtonPill {
    id: root
    property string key: "num"              // "num" or "caps"
    readonly property bool caps: key === "caps"
    readonly property bool locked: caps ? LockKeys.capsLock : LockKeys.numLock
    readonly property bool switchable: caps ? LockKeys.canSwitchCaps : LockKeys.canSwitchNum
    SeenBy { key: "lockKey"; on: root.seen }     // (its backend reads the lights while one is seen)

    // for screen readers: "Caps Lock, on". As a switch, its checked state says on/off (not the name too)
    readonly property string keyName: caps ? Language.t("lockKey.name.caps") : Language.t("lockKey.name.num")
    accessibleName: switchable ? keyName : locked ? Language.t("lockKey.spoken.on", { name: keyName }) : Language.t("lockKey.spoken.off", { name: keyName })
    Accessible.role: switchable ? Accessible.CheckBox : Accessible.StaticText
    Accessible.checkable: switchable
    Accessible.checked: locked

    clickable: switchable
    fixedWidth: Theme.pillHeight
    onClicked: if (switchable) LockKeys.toggle(key)

    // the background stays the box's: on is the bright glyph, off a faint one
    readonly property color glyphColor: locked ? Theme.buttonText : (hovered && switchable ? Theme.text : Theme.textFaint)
    Rectangle {     // a keycap: a square around the glyph, in its colour
        anchors.centerIn: parent
        anchors.horizontalCenterOffset: root.locked ? -Theme.px(2) : 0     // (room for the lock)
        width: Theme.px(15); height: width; radius: Theme.px(3)
        // (on a side bar turned back upright in its place: it's square)
        transform: Matrix4x4 { matrix: root.box ? root.box.uprightMatrix(Theme.px(15)) : Qt.matrix4x4() }
        color: "transparent"
        border.width: Math.max(1, Theme.px(1)); border.color: root.glyphColor
        Behavior on border.color { ColorAnimation { duration: Theme.ms(150) } }
        Glyph {
            anchors.centerIn: parent
            text: root.caps ? (root.locked ? "A" : "a") : "1"
            font.bold: root.locked
            color: root.glyphColor
        }
    }
    Glyph {     // the tiny lock while it's on
        visible: root.locked
        anchors.right: parent.right; anchors.top: parent.top
        anchors.rightMargin: Theme.px(3); anchors.topMargin: Theme.px(2)
        text: Theme.icon("locked")
        font.pixelSize: Theme.px(7)
        transform: Matrix4x4 { matrix: root.box ? root.box.uprightMatrix(width) : Qt.matrix4x4() }
        color: Theme.buttonText
        opacity: 0.8
    }
}
