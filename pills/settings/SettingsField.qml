import QtQuick
import qs.elements

// a small text field of ⚙'s cards: Enter or leaving it hands over what's typed (`picked`), Esc puts
// it back (`escaped`: the pages take the keyboard out to the sections). Its own file, not
// an inline component: an inline one new in an update isn't found when a running bar reloads in place
Rectangle {
    id: fld
    property string value                // what's set now
    property string placeholder
    property string accessibleName: ""   // what a screen reader calls it, when the placeholder doesn't say ("HH:MM")
    property bool selectOnFocus: false   // its text selected when it gets the focus: typing replaces it (a #rrggbb)
    property bool flat: false            // in a list of settings: raised, its frame only with the keyboard in it
    property bool bad: false             // what's typed can't be used: a red frame
    property bool stays: false           // Enter leaves the keyboard in it
    property real pad: Theme.space(flat ? 2 : 1.5)
    property alias text: input.text      // as typed
    property alias input: input
    readonly property bool focused: input.activeFocus
    signal picked(string text)           // (only when it isn't `value` already)
    signal entered()                     // Enter, after `picked`
    signal edited()                      // by typing
    signal escaped()
    function show() { input.text = value }      // back to what's set (what was typed can't be used)
    width: Theme.px(120); height: Theme.px(24); radius: Theme.px(6)
    color: flat ? Theme.bgRaised : Theme.bg
    border.width: Theme.px(1)
    border.color: bad && focused ? Theme.error : focused ? Theme.accent : flat ? "transparent" : Theme.border
    TextInput {
        id: input
        anchors.fill: parent; anchors.leftMargin: fld.pad; anchors.rightMargin: fld.pad
        verticalAlignment: TextInput.AlignVCenter
        clip: true
        selectByMouse: true
        activeFocusOnTab: !readOnly
        Accessible.name: fld.accessibleName || fld.placeholder
        Accessible.ignored: !visible
        color: Theme.text; selectionColor: Theme.bgSelect
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
        text: fld.value
        Connections { target: fld; function onValueChanged() { if (!input.activeFocus) input.text = fld.value } }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: !input.text && !input.preeditText    // (with the keyboard in it too, as TextBox)
            text: fld.placeholder
            color: Theme.textFaint
            font: input.font
        }
        function hand() { if (!readOnly && text.trim() !== fld.value) fld.picked(text.trim()) }
        function enter(e) { hand(); if (!fld.stays) fld.forceActiveFocus(); fld.entered(); e.accepted = true }
        onTextEdited: fld.edited()
        Keys.onReturnPressed: e => enter(e)
        Keys.onEnterPressed: e => enter(e)
        // put back, and out (escaped). Asked for before the bar's own Esc shortcut (BarNav.qml), which would
        // only take the keyboard away: that's leaving the field, and keeps what's typed
        Keys.onShortcutOverride: e => e.accepted = e.key === Qt.Key_Escape
        Keys.onEscapePressed: e => { fld.show(); fld.escaped(); if (activeFocus) fld.forceActiveFocus(); e.accepted = true }
        onActiveFocusChanged: if (!activeFocus) hand(); else if (fld.selectOnFocus) selectAll()
    }
}
