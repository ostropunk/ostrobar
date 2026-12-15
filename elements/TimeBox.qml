import QtQuick

// HH:MM in a box, set by scrolling over it or with ←/→ on the keyboard: the hours ±1 h, the minutes ±5 min.
// `minutes` (since midnight) is set from outside; the box only reports: nudged(delta), in minutes.
// On a 12-hour clock its hours say so, with AM/PM after.
Rectangle {
    id: box
    property int minutes: 0
    property string spoken              // the time in words for screen readers ("Starts 09:30")
    property var dateTime: ({})         // the pill's "dateTime" setting (DateTime.qml)
    property color ink: Theme.text
    property int textSize: Theme.fs("title")
    property int padding: Theme.px(8)
    signal nudged(int delta)
    width: row.implicitWidth + 2 * padding; height: Theme.px(32); radius: Theme.px(8)
    color: Theme.bgRaised
    border.width: Theme.px(1); border.color: Theme.border

    component Part: Text {
        id: part
        property int step                // minutes a notch
        property string unit
        function navAdjust(d) { box.nudged(d * step) }   // ←/→ with the keyboard (BarNav.qml)
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.SpinBox
        Accessible.name: box.spoken + ", " + unit
        Accessible.ignored: !visible
        color: wheel.containsMouse ? Theme.accent : box.ink
        font.family: Theme.font; font.pixelSize: box.textSize; font.bold: true
        WheelArea { id: wheel; anchors.fill: parent; hoverEnabled: true; onStep: dir => box.nudged(dir * part.step) }
    }
    Row {
        id: row
        anchors.centerIn: parent
        Part {
            id: hours
            step: 60; unit: Language.t("bar.time_hours")
            text: DateTime.hourOnFace(Math.floor(box.minutes / 60), box.dateTime)
        }
        Text { text: ":"; color: box.ink; font: hours.font }
        Part {
            step: 5; unit: Language.t("bar.time_minutes")
            text: Language.pad(box.minutes % 60)
        }
        Text {     // AM/PM on a 12-hour clock (its hours change it)
            readonly property string ap: DateTime.amPm(Math.floor(box.minutes / 60), box.dateTime)
            visible: ap !== ""
            Accessible.ignored: true
            text: " " + ap
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Math.min(box.textSize, Theme.fs("body"))
            anchors.baseline: hours.baseline
        }
    }
}
