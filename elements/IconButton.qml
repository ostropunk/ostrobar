import QtQuick

Rectangle {
    id: btn
    property string icon
    property int size: Theme.px(28)
    property int iconSize: Theme.px(13)
    property bool toggled: false      // for shuffle/repeat style toggles
    property bool primary: false      // the big play button
    property color fg: Theme.text
    property string hint: ""           // what it does, in words (screen readers; the glyph says nothing)
    signal clicked
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    Accessible.name: hint
    property bool toggleable: false     // shuffle, repeat: it's on or off (screen readers say which)
    property bool isOn: toggled         // …which, when that isn't `toggled` (its colour shows it otherwise)
    Accessible.checkable: toggleable
    Accessible.checked: isOn
    Accessible.onPressAction: btn.clicked()

    width: size; height: size; radius: size / 2
    color: primary ? (ma.containsMouse ? Theme.accent : Theme.highlight)
                   : (ma.containsMouse ? Theme.bgHigh : "transparent")
    Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
    scale: ma.pressed ? 0.9 : 1
    Behavior on scale { NumberAnimation { duration: Theme.ms(90) } }

    // Centre the icon on its visible ink, not its advance box: Nerd Font glyphs like
    // pause (⏸) are drawn off-centre inside their box. The play triangle gets a 1px
    // optical nudge right, because a triangle centred exactly looks shifted left.
    TextMetrics { id: ink; font: glyph.font; text: btn.icon }
    // The pause glyph's reported bounds don't match its ink, so it can't be centred
    // reliably: draw ⏸ as two bars on whole pixels instead.
    readonly property bool isPause: icon === Theme.icon("pause")
    PauseBars {
        visible: btn.isPause
        anchors.centerIn: parent
        size: btn.iconSize
        color: glyph.color
    }
    Text {
        id: glyph
        visible: !btn.isPause
        x: Math.round((btn.width - ink.tightBoundingRect.width) / 2 - ink.tightBoundingRect.x)
           + (btn.icon === Theme.icon("play") ? 1 : 0)
        anchors.verticalCenter: parent.verticalCenter
        text: btn.icon
        font.family: Theme.font
        font.pixelSize: btn.iconSize
        color: btn.primary ? Theme.textOnAccent : btn.toggled ? Theme.highlight : btn.fg
    }
    Rectangle {   // little "on" dot under toggles
        visible: btn.toggled && !btn.primary
        width: Theme.px(4); height: Theme.px(4); radius: Theme.px(2)
        color: Theme.highlight
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Theme.px(1)
    }
    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: btn.clicked()
    }
}
