import QtQuick

// Things in a card's top row, centred on it like CardHeading, whichever way the card is shown (a card:
// beside the box's tabs; a panel: its own top row): buttons at its far end (refresh, settings, Do not
// disturb …: `atStart: false`, the default), or a card's own tabs where a title would be (departures'
// Departures | Trip: `atStart: true`).
//     CardHeaderRow { pill: root; IconButton { … } }
// A CardRow: ←/→ along it with the keyboard.
CardRow {
    property Item pill: null
    property bool atStart: false
    readonly property bool inPanel: pill ? pill.style === "panel" : false
    readonly property Item box: pill ? pill.box : null
    readonly property real near: inPanel || !box ? Theme.px(16) : box.headerLeft + Theme.px(14)
    readonly property real far: inPanel || !box ? (parent ? parent.width : 0) : box.headerRight
    x: atStart ? near : far - Theme.space(2) - width
    y: (inPanel ? Theme.panelRowY : 0) + Math.round(((inPanel ? Theme.panelRow : Theme.pillHeight) - height) / 2)
}
