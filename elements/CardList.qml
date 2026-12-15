import QtQuick

// A card's rows, one under the other (a list of themes, updates, apps; a card's sections): ↑/↓
// move from row to row with the keyboard (BarNav.qml, elements/CardNavigation.js), landing in the next row
// on the same place in it (its second chip → the next row's second). A list of like things (themes,
// updates, apps) sets announcePosition: a screen reader then hears a row's place ("3 of 8") on its
// first stop; a card's sections, one under the other, don't.
// A scrolling list (a ListView) is one too: give it `readonly property string cardLayout: "list"`.
Column {
    readonly property string cardLayout: "list"
    property bool announcePosition: false
    spacing: Theme.space(1)
    Accessible.role: Accessible.List
    Accessible.ignored: !visible
}
