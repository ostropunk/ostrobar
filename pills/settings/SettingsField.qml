import QtQuick
import qs.elements

// a small text field of ⚙'s cards: Enter or leaving it hands over what's typed (`picked`), Esc puts
// it back (`escaped`: SettingsPill's Field takes the keyboard out to the sections). Its own file, not
// an inline component: an inline one new in an update isn't found when a running bar reloads in place
Rectangle {
    id: fld
    property string value                // what's set now
    property string placeholder
    property string accessibleName: ""   // what a screen reader calls it, when the placeholder doesn't say ("HH:MM")
    property bool selectOnFocus: false   // its text selected when it gets the focus: typing replaces it (a #rrggbb)
    signal picked(string text)
    signal escaped()
    width: Theme.px(120); height: Theme.px(24); radius: Theme.px(6)
    color: Theme.bg
    border.width: Theme.px(1); border.color: input.activeFocus ? Theme.accent : Theme.border
    TextInput {
        id: input
        anchors.fill: parent; anchors.leftMargin: Theme.space(1.5); anchors.rightMargin: Theme.space(1.5)
        verticalAlignment: TextInput.AlignVCenter
        clip: true
        selectByMouse: true
        activeFocusOnTab: true
        Accessible.name: fld.accessibleName || fld.placeholder
        Accessible.ignored: !visible
        color: Theme.text; selectionColor: Theme.bgSelect
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
        text: fld.value
        Connections { target: fld; function onValueChanged() { if (!input.activeFocus) input.text = fld.value } }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: !input.text && !input.activeFocus
            text: fld.placeholder
            color: Theme.textFaint
            font: input.font
        }
        function hand() { if (text.trim() !== fld.value) fld.picked(text.trim()) }
        Keys.onReturnPressed: e => { hand(); fld.forceActiveFocus(); e.accepted = true }
        Keys.onEnterPressed: e => { hand(); fld.forceActiveFocus(); e.accepted = true }
        Keys.onEscapePressed: e => { text = fld.value; fld.escaped(); e.accepted = true }   // put back (and out: escaped)
        onActiveFocusChanged: if (!activeFocus) hand(); else if (fld.selectOnFocus) selectAll()
    }
}
