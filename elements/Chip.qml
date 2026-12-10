import QtQuick

// Small rounded text button (timer presets, Day/Week toggle, "Today", …)
Rectangle {
    id: chip
    property string text
    property string accessibleName: ""      // for screen readers when the text is a sign ("+"); else the text
    property bool toggles: true             // false: an action ("Today"), not on/off: a screen reader doesn't say "off"
    property bool selected: false
    property color accent: Theme.highlight
    property int pixelSize: Theme.fs("body")
    property int padding: Theme.space(2)
    property color dot: "transparent"   // optional coloured dot before the text
    readonly property bool hasDot: dot.a > 0
    signal clicked

    // the keyboard: Tab reaches it (a pill that uses Tab itself takes it first), Space or Enter clicks
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    Accessible.name: Accessibility.clean(accessibleName || text)
    Accessible.checkable: toggles
    Accessible.checked: selected
    Accessible.onPressAction: chip.clicked()
    Keys.onPressed: e => {
        if ([Qt.Key_Space, Qt.Key_Return, Qt.Key_Enter].includes(e.key)) { chip.clicked(); e.accepted = true }
    }
    border.width: activeFocus ? 2 : 0
    border.color: Theme.accent
    implicitWidth: Math.ceil(label.implicitWidth) + padding * 2 + (hasDot ? Theme.px(12) : 0)
    implicitHeight: Theme.control
    radius: height / 2
    color: selected ? Theme.border : ma.containsMouse ? Theme.bgHigh : Theme.bgRaised
    Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
    scale: ma.pressed ? 0.94 : 1
    Behavior on scale { NumberAnimation { duration: Theme.ms(90) } }

    Text {
        id: label
        x: Math.round((chip.width - implicitWidth) / 2) + (chip.hasDot ? Theme.px(6) : 0)
        y: Math.round((chip.height - implicitHeight) / 2)
        text: chip.text
        color: chip.selected ? chip.accent : ma.containsMouse ? Theme.text : Theme.textSoft
        font.family: Theme.font; font.pixelSize: chip.pixelSize
    }
    Rectangle {
        visible: chip.hasDot
        x: chip.padding - 1
        anchors.verticalCenter: parent.verticalCenter
        width: Theme.px(7); height: Theme.px(7); radius: Theme.px(4)
        color: chip.dot
    }
    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: chip.clicked()
    }
}
