import QtQuick
import qs.elements

// a drop-down: the choice as a button ("Solnedgång ▾"); a click (or Enter) opens the list of the
// choices under it, over the page (the host's dropLayer: no card or scrolling page clips it; above
// the button when there's no room below). A pick, a click anywhere outside, Esc or scrolling closes
// it. While it's open the keyboard stays in the list (host.navModal, BarNav.qml), landing on the current
// choice (host.navFocusHint); after a pick or Esc it's back on the button (host.navBackTo, navBack).
// A pick that rebuilds the list it's in (an automation saved) makes the button anew: the new one with
// the same `navId` takes the keyboard back. Its own file: see SettingsField.qml
Row {
    id: sel
    property string label                   // what it picks, for a screen reader ("Starts")
    property var options: []                // [[value, text], …]
    property var value
    property var host                       // SettingsPill: its dropLayer, openDrop, navBackTo
    property string navId: ""               // a name that stays when it's made anew ("2-from-at")
    signal chosen(var value)
    property bool open: false
    Component.onCompleted: if (navId && host && host.navBackId === navId) host.navBackItem = selButton
    readonly property string current: (options.find(o => o[0] === value) ?? [null, ""])[1]
    readonly property Item button: selButton
    readonly property Item listItem: list
    // the row the keyboard lands on when it opens: the current choice, else the first
    readonly property Item focusItem: (rows.count ? rows.itemAt(Math.max(0, options.findIndex(o => o[0] === value))) : null) ?? null
    onOpenChanged: {
        if (open) place();
        if (!host) return;
        if (open) host.openDrop = sel;
        else if (host.openDrop === sel) host.openDrop = null;
    }
    Component.onDestruction: if (host?.openDrop === sel) host.openDrop = null
    function close() { open = false }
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

    // under the button, in the layer's coordinates (at opening: a scroll closes it)
    function place() {
        const layer = list.parent;
        if (!layer) return;
        const p = selButton.mapToItem(layer, 0, 0);
        const below = layer.height - (p.y + selButton.height) - Theme.space(2);
        const above = p.y - Theme.space(2);
        const want = Math.min(column.implicitHeight + 2 * list.pad, Theme.px(320));
        const down = below >= want || below >= above;
        list.height = Math.min(want, down ? below : above);
        list.y = down ? p.y + selButton.height + Theme.space(0.5) : p.y - list.height - Theme.space(0.5);
        list.x = Math.max(Theme.space(1), Math.min(p.x, layer.width - list.width - Theme.space(1)));
    }

    // a click anywhere else (or the wheel) closes it; not a stop for the keyboard (no pointing cursor)
    MouseArea {
        parent: sel.host?.dropLayer ?? null
        visible: sel.open && parent !== null
        anchors.fill: parent ?? undefined
        acceptedButtons: Qt.AllButtons
        onPressed: sel.open = false
        onWheel: sel.open = false
    }
    Rectangle {
        id: list
        readonly property real pad: Theme.space(1)
        parent: sel.host?.dropLayer ?? null
        visible: sel.open && parent !== null
        width: Math.max(selButton.width, column.implicitWidth + 2 * pad)
        radius: Theme.px(8)
        color: Theme.bgSolid
        border.width: 1; border.color: Theme.border
        // its rows in order for the keyboard (elements/CardNavigation.js)
        readonly property string cardLayout: "list"
        Flickable {
            anchors.fill: parent; anchors.margins: list.pad
            contentHeight: column.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: column
                width: parent.width
                readonly property string cardLayout: "list"
                Repeater {
                    id: rows
                    model: sel.options
                    Rectangle {
                        id: row
                        required property var modelData
                        required property int index
                        readonly property bool isCurrent: modelData[0] === sel.value
                        width: column.width
                        implicitWidth: rowText.implicitWidth + Theme.space(6)
                        height: Theme.control
                        radius: Theme.px(6)
                        color: rowMouse.containsMouse ? Theme.bgHigh : row.isCurrent ? Theme.bgRaised : "transparent"
                        readonly property bool a11ySpeaks: true
                        Accessible.role: Accessible.MenuItem
                        Accessible.name: modelData[1]
                        Accessible.checkable: true
                        Accessible.checked: row.isCurrent
                        Accessible.onPressAction: row.pick()
                        Text {
                            id: rowText
                            anchors.verticalCenter: parent.verticalCenter
                            x: Theme.space(3)
                            text: row.modelData[1]
                            color: row.isCurrent ? Theme.accent : Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: row.isCurrent
                        }
                        // (all read first: closing takes this row, and the pick may take the whole list)
                        function pick() {
                            const v = modelData[0], s = sel, back = selButton;
                            s.host?.navBackTo(back, s.navId);
                            s.open = false;
                            if (v !== s.value) s.chosen(v);
                        }
                        MouseArea { id: rowMouse; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: row.pick() }
                    }
                }
            }
        }
    }
}
