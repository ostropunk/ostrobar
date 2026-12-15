import QtQuick

// Cells side by side that wrap onto more lines (a stop's lines, places, tags): ←/→ move along it,
// ↑/↓ to the line above / below (the cell nearest sideways), past its first / last line out of it
// (BarNav.qml, elements/CardNavigation.js).
Flow {
    readonly property string cardLayout: "flow"
    spacing: Theme.space(1)
}
