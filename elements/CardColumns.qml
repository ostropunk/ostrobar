import QtQuick

// Panes side by side (mail's folders, list and message; the calendar's month and its agenda): ↑/↓
// stay in a pane, ←/→ at a pane's edge cross to the one beside, landing level with where it was
// (BarNav.qml, elements/CardNavigation.js). Each child is a pane; give them their widths.
Row {
    readonly property string cardLayout: "columns"
    spacing: Theme.space(3)
}
