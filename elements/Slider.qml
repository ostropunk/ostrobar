import QtQuick

// A horizontal slider: drag the handle or click the track, scroll to step.
// `value` is set from outside (it follows the real value); the slider only reports:
//   moved(v)   while the user changes it (already snapped to stepSize and kept in from…to)
//   released() when they let go (or after a step: scroll, ←/→)
// `quiet`: a thin line until the pointer is on it, then the handle shows (sound, the seek bar)
Item {
    id: sl
    property real from: 0
    property real to: 100
    property real stepSize: 1
    property real step: stepSize     // one notch of scroll, one ←/→
    property real limit: to          // how far those steps go: past the end of the track (sound: 150 %)
    property bool scrolls: true      // false: the wheel isn't ours (the seek bar)
    property bool quiet: false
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
    function navAdjust(d) { moved(snap(value + d * step, limit)); released() }
    // the keyboard's ring goes round the handle (not an empty box round the whole track), a circle;
    // round the whole of a quiet one, whose handle doesn't show
    property Item navRingTarget: quiet ? null : handle
    readonly property var navRingRadius: quiet ? undefined : handle.width / 2 + 3

    implicitWidth: Theme.px(120)
    implicitHeight: Theme.px(18)

    function snap(v, end = to) {
        v = Math.max(from, Math.min(end, v));
        return Math.round((v - from) / stepSize) * stepSize + from;
    }
    readonly property real frac: to > from ? (Math.max(from, Math.min(to, value)) - from) / (to - from) : 0

    readonly property bool held: ma.pressed || ma.containsMouse
    // where the handle's middle goes: inside the ends of the track, or from end to end when quiet
    readonly property real inset: quiet ? 0 : handle.width / 2

    Rectangle {   // the track
        id: groove
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width; height: sl.quiet && sl.held ? Theme.px(6) : Theme.px(4); radius: height / 2
        Behavior on height { NumberAnimation { duration: Theme.ms(120) } }
        color: Theme.bgHigh
    }
    Rectangle {   // the part up to the handle
        anchors.verticalCenter: parent.verticalCenter
        width: handle.x + handle.width / 2; height: groove.height; radius: groove.radius
        color: sl.accent
    }
    Rectangle {
        id: handle
        anchors.verticalCenter: parent.verticalCenter
        visible: !sl.quiet || sl.held
        x: sl.quiet ? sl.frac * sl.width - width / 2 : Math.round(sl.frac * (sl.width - width))
        width: Theme.px(sl.quiet ? 11 : 12); height: width; radius: width / 2
        color: sl.held ? Theme.text : sl.accent
        border.width: sl.quiet ? 0 : Theme.px(2); border.color: Theme.bg
    }
    // (under the mouse area, whose pointing hand it would hide)
    WheelArea { anchors.fill: ma; enabled: sl.scrolls; onStep: dir => sl.navAdjust(dir) }
    MouseArea {
        id: ma
        anchors.fill: parent
        anchors.topMargin: -Theme.space(1); anchors.bottomMargin: -Theme.space(1)
        hoverEnabled: true
        preventStealing: true
        cursorShape: Qt.PointingHandCursor
        function at(mx) { return sl.snap(sl.from + (mx - sl.inset) / Math.max(1, sl.width - 2 * sl.inset) * (sl.to - sl.from)) }
        onPressed: m => sl.moved(at(m.x))
        onPositionChanged: m => { if (pressed) sl.moved(at(m.x)) }
        onReleased: sl.released()
    }
}
