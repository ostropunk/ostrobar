import QtQuick
import qs.elements
import qs.pills.music

// elapsed ——●—— total, click or drag to seek
Item {
    id: bar
    property int fontSize: Theme.fs("small")
    implicitHeight: Theme.px(16)
    property real target: 0     // where it's being dragged (s): the track goes there when let go
    readonly property real shown: slider.pressed ? target : Music.position

    Text {
        id: elapsed
        width: Theme.px(38)
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        text: DateTime.clock(Math.floor(bar.shown))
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
    Slider {
        id: slider
        anchors.left: elapsed.right; anchors.right: total.left
        anchors.leftMargin: Theme.space(1.5); anchors.rightMargin: Theme.space(1.5)
        height: parent.height
        quiet: true
        scrolls: false
        to: Music.length; stepSize: 0.1
        step: 5                 // ←/→: 5 s back / ahead
        value: bar.shown
        accent: Theme.highlight
        navRingTarget: bar      // the times too
        // for screen readers: "Position 1:23 of 5:43" (←/→ say the new one)
        Accessible.name: Language.t("music.position_of", { position: DateTime.clock(Math.floor(Music.position)), length: DateTime.clock(Math.floor(Music.length)) })
        onMoved: v => bar.target = v
        onReleased: if (Music.length > 0) Music.seek(Math.min(1, bar.target / Music.length))
    }
}
