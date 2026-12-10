import QtQuick
import qs.elements

// a small drop-down: the choice as a button ("Solnedgång ▾"); a click (or Enter) folds the other
// choices out right after it, picking one folds them away again, the keyboard back on the button
// (host.navBackTo). Inline, not a popup: nothing to clip in a card that scrolls. A pick that rebuilds
// the list it's in (an automation saved) makes the button anew: the new one with the same `navId`
// takes the keyboard back. Its own file: see SettingsField.qml
Row {
    id: sel
    property string label                   // what it picks, for a screen reader ("Starts")
    property var options: []                // [[value, text], …]
    property var value
    property var host                       // SettingsPill: the keyboard goes back here (navBackTo)
    property string navId: ""               // a name that stays when it's made anew ("2-from-at")
    signal chosen(var value)
    property bool open: false
    Component.onCompleted: if (navId && host && host.navBackId === navId) host.navBack = selButton
    readonly property string current: (options.find(o => o[0] === value) ?? [null, ""])[1]
    spacing: Theme.space(1)
    Chip {
        id: selButton
        text: (sel.current || "–") + "  ▾"
        accessibleName: Language.t("settings.choice_in", { label: sel.label, choice: sel.current || "–" })
        toggles: false
        implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
        selected: sel.open; accent: Theme.accent
        onClicked: sel.open = !sel.open
    }
    Repeater {
        model: sel.open ? sel.options.filter(o => o[0] !== sel.value) : []
        Chip {
            required property var modelData
            text: modelData[1]
            toggles: false
            implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
            // (all read first: folding away takes this chip, and the pick may take the whole list)
            onClicked: {
                const v = modelData[0], s = sel, back = selButton;
                s.host?.navBackTo(back, s.navId);
                s.open = false;
                s.chosen(v);
            }
        }
    }
}
