import QtQuick

// A horizontal slider: drag the handle or click the track, scroll to step.
// `value` is set from outside (it follows the real value); the slider only reports:
//   moved(v)   while the user changes it (already snapped to stepSize and kept in from…to)
//   released() when they let go (or after a scroll step)
Item {
    id: sl
    property real from: 0
    property real to: 100
    property real stepSize: 1
    property real value: 0
    property color accent: Theme.accent
    readonly property bool pressed: ma.pressed
    signal moved(real value)
    signal released()
    property string accessibleName: ""     // what it sets ("Volume"), for screen readers
    Accessible.role: Accessible.Slider
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    property string accessibleValue: ""     // its value in words or as shown ("85%"), else the number
    Accessible.name: Accessibility.label(accessibleName, accessibleValue || String(Math.round(value)))
    // ←/→ with the keyboard (BarNav.qml): a step, as if dragged and let go
    function navAdjust(d) { moved(snap(value + d * stepSize)); released() }
    // the keyboard's ring goes round the handle (not an empty box round the whole track), a circle
    readonly property Item navRingTarget: handle
    readonly property real navRingRadius: handle.width / 2 + 3

    implicitWidth: Theme.px(120)
    implicitHeight: Theme.px(18)

    function snap(v) {
        v = Math.max(from, Math.min(to, v));
        return Math.round((v - from) / stepSize) * stepSize + from;
    }
    readonly property real frac: to > from ? (Math.max(from, Math.min(to, value)) - from) / (to - from) : 0

    Rectangle {   // the track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width; height: Theme.px(4); radius: Theme.px(2)
        color: Theme.bgHigh
    }
    Rectangle {   // the part up to the handle
        anchors.verticalCenter: parent.verticalCenter
        width: handle.x + handle.width / 2; height: Theme.px(4); radius: Theme.px(2)
        color: sl.accent
    }
    Rectangle {
        id: handle
        anchors.verticalCenter: parent.verticalCenter
        x: Math.round(sl.frac * (sl.width - width))
        width: Theme.px(12); height: Theme.px(12); radius: Theme.px(6)
        color: ma.pressed || ma.containsMouse ? Theme.text : sl.accent
        border.width: Theme.px(2); border.color: Theme.bg
    }
    MouseArea {
        id: ma
        anchors.fill: parent
        anchors.topMargin: -Theme.space(1); anchors.bottomMargin: -Theme.space(1)
        hoverEnabled: true
        preventStealing: true
        cursorShape: Qt.PointingHandCursor
        function at(mx) { return sl.snap(sl.from + (mx - handle.width / 2) / Math.max(1, sl.width - handle.width) * (sl.to - sl.from)) }
        onPressed: m => sl.moved(at(m.x))
        onPositionChanged: m => { if (pressed) sl.moved(at(m.x)) }
        onReleased: sl.released()
        onWheel: w => { sl.moved(sl.snap(sl.value + (w.angleDelta.y > 0 ? 1 : -1) * sl.stepSize)); sl.released() }
    }
}
