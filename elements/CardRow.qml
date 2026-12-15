import QtQuick

// Cells side by side (a row's chips and buttons, a toolbar): ←/→ move along it with the keyboard
// (BarNav.qml, elements/CardNavigation.js); past its end they go on to the next stop in reading order.
Row {
    readonly property string cardLayout: "row"
    spacing: Theme.space(1.5)
}
