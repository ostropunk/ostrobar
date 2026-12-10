import QtQuick

// Small rounded button on a notification card (the app's actions, Reply, Open).
Rectangle {
    id: ab
    property string label
    property string accessibleName: ""      // for screen readers when the label is only an icon; else the label
    property bool accent: false
    signal clicked
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    Accessible.name: accessibleName || Accessibility.clean(label)
    Accessible.onPressAction: ab.clicked()
    width: abText.implicitWidth + Theme.px(20); height: Theme.px(24); radius: Theme.px(6)
    color: abm.containsMouse ? (accent ? Theme.accent : Theme.bgSelect) : (accent ? Theme.bgSelect : Theme.border)
    Text {
        id: abText
        anchors.centerIn: parent
        text: ab.label
        color: abm.containsMouse && ab.accent ? Theme.textOnAccent : Theme.text
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
    MouseArea { id: abm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: ab.clicked() }
}
