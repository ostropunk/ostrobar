import QtQuick

// A card's title in its top row, in the same place on every card, whichever way it's shown (the user
// may choose either for any card pill, CardPill.style):
//   - a card (grown out of its box): beside the box's tabs (PillBox.headerLeft), 16 px after them,
//     centred on the tabs' row
//   - a panel (below the bar): 16 px in, centred on the panel's top row (Theme.panelRowY, panelRow)
//     CardHeading { pill: root; text: Language.t("bar.updates") }
// `fill: true`: as wide as the row's room (a long line that's cut short with "…", weather's place).
// Its look can be changed as any Text's (weather's is a line of text, not a title; a client's title
// in a panel is bigger). Buttons at the other end of that row: CardHeaderRow.
// tests/layout_test.py checks that nothing is placed beside the tabs by hand.
Heading {
    property Item pill: null
    property bool fill: false
    readonly property bool inPanel: pill ? pill.style === "panel" : false
    readonly property Item box: pill ? pill.box : null
    x: inPanel || !box ? Theme.px(16) : box.headerLeft + Theme.px(16)
    y: inPanel ? Theme.panelRowY : 0
    width: fill ? Math.max(0, (inPanel || !box ? (parent ? parent.width : 0) : box.headerRight) - x - Theme.px(10)) : implicitWidth
    height: inPanel ? Theme.panelRow : Theme.pillHeight
    verticalAlignment: Text.AlignVCenter
    elide: Text.ElideRight
}
