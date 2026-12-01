import QtQuick

// A pill's tab: its parts (Glyphs, an image, a smaller TabRow) in a row, each centred on the tab, as a
// Row would; on a side bar (its pill's upright slot has `sideChars`: CardPill / ButtonPill) stacked
// instead, each centred across the bar. Use it for a tab's rows (tests/layout_test.py checks), so a
// pill reads the right way on every edge:
//     tab: TabRow { spacing: Theme.space(1.5); Glyph { … icon: true } Glyph { text: root.count } }
// (Its parts don't anchor themselves: it places them, each centred across the row. An
// `anchors.verticalCenter: parent.verticalCenter` on one is let go.)
Item {
    id: tr
    property real spacing: 0
    readonly property Item slot: { let p = parent; while (p && p.sideChars === undefined) p = p.parent; return p }
    readonly property bool stacked: (slot?.sideChars ?? 0) > 0
    // its parts on show (a Repeater sits among them without a size), and where each goes
    readonly property var places: {
        const kids = [...children].filter(c => c.visible && (c.width > 0 || c.height > 0));
        const gap = spacing;
        let at = 0;
        const list = [];
        for (const c of kids) { list.push([c, at]); at += (stacked ? c.height : c.width) + gap }
        return { list: list, total: Math.max(0, at - gap), across: Math.max(0, ...kids.map(c => stacked ? c.width : c.height)) };
    }
    onPlacesChanged: Qt.callLater(place)
    onWidthChanged: if (stacked) Qt.callLater(place)
    onHeightChanged: if (!stacked) Qt.callLater(place)
    function place() {
        for (const [c, at] of places.list) {
            // (it places them: a part's own anchor goes. An anchor line always reads as set in
            // Qt 6, so "only where it doesn't anchor itself" can't be asked: tests/tabrow_test.sh)
            c.anchors.verticalCenter = undefined;
            if (stacked) {
                c.y = at;
                c.x = Math.round((width - c.width) / 2);
            } else {
                c.x = at;
                c.y = Math.round((height - c.height) / 2);
            }
        }
    }
    width: implicitWidth
    height: implicitHeight
    implicitWidth: stacked ? places.across : places.total
    implicitHeight: stacked ? places.total : Theme.pillHeight
}
