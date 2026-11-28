import QtQuick

// Scroll input that works here (WheelHandler never received wheel events on this setup).
// Emits one step per mouse-wheel notch; touchpad scrolling is accumulated so a small swipe
// doesn't fire a burst of steps. Doesn't take clicks or hover, so put it on top of things.
MouseArea {
    id: area
    signal step(int direction)   // +1 = scroll up, -1 = scroll down
    property real acc: 0
    acceptedButtons: Qt.NoButton
    onWheel: e => {
        // Shift+wheel isn't ours: the bar scrolls with it while it's too wide (Bar.qml)
        if (e.modifiers & Qt.ShiftModifier) { e.accepted = false; return }
        acc += e.angleDelta.y !== 0 ? e.angleDelta.y : e.pixelDelta.y * 4;
        while (acc >= 120)  { acc -= 120; area.step(1) }
        while (acc <= -120) { acc += 120; area.step(-1) }
    }
}
