import QtQuick

// Cells in rows and aligned columns (the calendar's days, emoji, a label and its control row after
// row): the arrows move in both directions, ↑/↓ keeping the column, ←/→ within the row (BarNav.qml,
// elements/CardNavigation.js). Set `columns`; the cells fill it left to right, row by row (no spans).
Grid {
    readonly property string cardLayout: "grid"
    columns: 2
    rowSpacing: Theme.space(1)
    columnSpacing: Theme.space(1.5)
    flow: Grid.LeftToRight
    Accessible.role: Accessible.Table
    Accessible.ignored: !visible
}
