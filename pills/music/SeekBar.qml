import QtQuick
import qs.elements
import qs.pills.music

// elapsed ——●—— total, click or drag to seek
Item {
    id: bar
    property int fontSize: Theme.fs("small")
    implicitHeight: Theme.px(16)
    // ←/→ with the keyboard (BarNav.qml): 5 s back / ahead
    // for screen readers: "Position 1:23 of 5:43" (←/→ say the new one)
    readonly property bool a11ySpeaks: true
    Accessible.role: Accessible.Slider
    Accessible.name: Language.t("music.position_of", { position: DateTime.clock(Math.floor(Music.position)), length: DateTime.clock(Math.floor(Music.length)) })
    Accessible.ignored: !visible
    function navAdjust(d) { if (Music.length > 0) Music.seek(Math.max(0, Math.min(1, (Music.position + d * 5) / Music.length))) }

    Text {
        id: elapsed
        width: Theme.px(38)
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        text: DateTime.clock(Math.floor(ma.pressed ? ma.frac * Music.length : Music.position))
        color: Theme.textDim
        font.family: Theme.font; font.pixelSize: bar.fontSize
    }
    Text {
        id: total
        width: Theme.px(38)
        horizontalAlignment: Text.AlignRight
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        text: DateTime.clock(Math.floor(Music.length))
        color: Theme.textDim
        font.family: Theme.font; font.pixelSize: bar.fontSize
    }
    Item {
        id: track
        anchors.left: elapsed.right; anchors.right: total.left
        anchors.leftMargin: Theme.space(1.5); anchors.rightMargin: Theme.space(1.5)
        height: parent.height
        readonly property real value: ma.pressed ? ma.frac : Music.progress

        Rectangle {
            id: groove
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: ma.containsMouse || ma.pressed ? Theme.px(6) : Theme.px(4)
            Behavior on height { NumberAnimation { duration: Theme.ms(120) } }
            radius: height / 2
            color: Theme.bgHigh
            Rectangle {
                width: parent.width * track.value
                height: parent.height
                radius: parent.radius
                color: Theme.highlight
            }
        }
        Rectangle {
            visible: ma.containsMouse || ma.pressed
            width: Theme.px(11); height: Theme.px(11); radius: Theme.px(6)
            color: Theme.text
            x: track.width * track.value - width / 2
            anchors.verticalCenter: parent.verticalCenter
        }
        MouseArea {
            id: ma
            anchors.fill: parent
            anchors.topMargin: -Theme.space(1); anchors.bottomMargin: -Theme.space(1)
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            property real frac: 0
            function upd(x) { frac = Math.max(0, Math.min(1, x / track.width)) }
            onPressed: m => upd(m.x)
            onPositionChanged: m => { if (pressed) upd(m.x) }
            onReleased: Music.seek(frac)
        }
    }
}
