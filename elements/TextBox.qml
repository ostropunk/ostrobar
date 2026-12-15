import QtQuick

// A one-line text field (a search, a title, an SMS): an optional label before it, a placeholder
// (shown until something is typed, with the keyboard in it too), accepted on Enter, every key to `key`
// first (set event.accepted to keep it), Tab / Shift+Tab to next / prev. A click anywhere in it gives it
// the keyboard; `focused`: it has it (a card that needs pinning for that: onFocusedChanged).
Rectangle {
    id: fld
    property alias text: fin.text
    property alias input: fin
    property string label
    property string placeholder
    property color ink: Theme.text
    property color faint: Theme.textFaint          // the placeholder's
    property color selection: Theme.bgSelect
    property int textSize: Theme.fs("body")
    property real pad: Theme.px(10)
    property bool ownEsc: false      // `key` uses Esc itself, with the keyboard navigation on too (else that only stops the typing)
    readonly property bool focused: fin.activeFocus
    signal accepted
    signal edited                // by typing, not when `text` is set
    signal key(var event)        // every key press in the input (set event.accepted to keep it)
    // Tab / Shift+Tab move here (text inputs aren't in Qt's tab chain by themselves)
    property Item next: null
    property Item prev: null

    height: Theme.px(30); radius: Theme.px(7)
    color: Theme.bgRaised
    border.width: Theme.px(1)
    border.color: fin.activeFocus ? Theme.accent : Theme.border

    Text {
        id: flab
        x: fld.pad; anchors.verticalCenter: parent.verticalCenter
        text: fld.label
        color: Theme.textDim
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
        width: fld.label ? Theme.px(56) : 0
    }
    TextInput {
        id: fin
        Accessible.name: Accessibility.clean(fld.label || fld.placeholder)
        Accessible.ignored: !visible
        x: fld.pad + flab.width
        width: parent.width - x - fld.pad
        anchors.verticalCenter: parent.verticalCenter
        clip: true
        color: fld.ink
        selectionColor: fld.selection
        selectByMouse: true
        font.family: Theme.font; font.pixelSize: fld.textSize
        onTextEdited: fld.edited()
        Keys.onShortcutOverride: e => e.accepted = fld.ownEsc && e.key === Qt.Key_Escape     // (before BarNav.qml's Esc shortcut)
        Keys.onPressed: e => {
            fld.key(e);
            if (e.accepted) return;
            // Enter is handled here only: let on to the card as well it would act twice (choose a stop
            // and then use the row under it, in one press)
            if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { fld.accepted(); e.accepted = true; return }
            const back = e.key === Qt.Key_Backtab || (e.key === Qt.Key_Tab && (e.modifiers & Qt.ShiftModifier));
            const to = back ? fld.prev : e.key === Qt.Key_Tab ? fld.next : null;
            if (to && to.visible) { to.forceActiveFocus(); e.accepted = true }
        }
    }
    Text {
        x: fin.x; anchors.verticalCenter: parent.verticalCenter
        visible: fin.text === "" && !fin.preeditText    // (with the keyboard in it too: a field that has it from the start says what it's for)
        text: fld.placeholder
        color: fld.faint
        font.family: Theme.font; font.pixelSize: fld.textSize
    }
    TapHandler { onTapped: fin.forceActiveFocus() }
}
