import QtQuick

// Single-line text that scrolls like a ticker when it doesn't fit.
// Loop: rest at the start (so the beginning — e.g. the artist — is readable),
// scroll left until the trailing copy reaches the start, snap back, rest again.
// Short text that fits just sits still.
Item {
    id: root

    property string text
    property color color: Theme.text
    property string fontFamily: Theme.font
    property int pixelSize: Theme.fontSize
    property bool bold: false
    property color fadeColor: Theme.bg     // background behind the text, for the edge fades
    property bool running: true             // pause scrolling while the text isn't shown
    property int pauseMs: 3000              // rest at the start before each pass
    property real speed: Theme.px(40)       // px per second
    property int gap: Theme.px(56)                    // space between the end and the repeated start

    readonly property int textWidth: Math.ceil(label.implicitWidth)
    readonly property bool overflowing: textWidth > width
    property real offset: 0

    implicitWidth: textWidth
    implicitHeight: Math.ceil(label.implicitHeight)
    clip: true

    Text {
        id: label
        x: -Math.round(root.offset)          // whole pixels keep the glyphs crisp while moving
        text: root.text
        color: root.color
        font.family: root.fontFamily; font.pixelSize: root.pixelSize; font.bold: root.bold
    }
    Text {   // trailing copy for the seamless wrap-around
        visible: root.overflowing
        x: label.x + root.textWidth + root.gap
        text: root.text
        color: root.color
        font.family: root.fontFamily; font.pixelSize: root.pixelSize; font.bold: root.bold
    }

    // soft edges instead of a hard cut (plain gradients, no layers, so text stays sharp)
    Rectangle {
        visible: root.overflowing && root.offset > 0
        width: Theme.px(10); height: parent.height
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: root.fadeColor }
            GradientStop { position: 1; color: Qt.alpha(root.fadeColor, 0) }
        }
    }
    Rectangle {
        visible: root.overflowing
        anchors.right: parent.right
        width: Theme.px(10); height: parent.height
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.alpha(root.fadeColor, 0) }
            GradientStop { position: 1; color: root.fadeColor }
        }
    }

    SequentialAnimation {
        id: anim
        running: root.running && root.overflowing && root.visible && !Theme.reduceMotion
        loops: Animation.Infinite
        PauseAnimation { duration: Theme.ms(root.pauseMs) }
        NumberAnimation {
            target: root; property: "offset"
            from: 0; to: root.textWidth + root.gap
            duration: (root.textWidth + root.gap) / root.speed * 1000
        }
        PropertyAction { target: root; property: "offset"; value: 0 }   // copy is exactly where the start was
        onRunningChanged: if (!running) root.offset = 0
    }

    // new track / new size → start over from the beginning (with the rest first)
    function reset() {
        offset = 0;
        if (anim.running) anim.restart();
    }
    onTextChanged: reset()
    onWidthChanged: reset()
}
