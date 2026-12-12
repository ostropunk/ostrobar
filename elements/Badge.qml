import QtQuick

// A mark on the top end corner of what it's in (a pill's glyph): a count, a dot (a state, as the
// bell's while a mode holds notifications back) or a small glyph (the lock key's lock, `glyph`, in
// `color`, no background). Put it inside the Glyph it marks:
//     Glyph { text: Theme.icon("mail"); icon: true; Badge { count: Mail.unread } }
// A count shows only on a side bar with the pill's text off (`sideText`, Glyph), where the count's
// own text goes: the badge stands in for it, "99+" past 99. A dot or a glyph shows wherever it's on.
Item {
    id: b
    property int count: 0
    property bool dot: false
    property string glyph: ""
    property color color: Theme.accent
    readonly property Item slot: { let p = parent; while (p && p.sideChars === undefined) p = p.parent; return p }
    readonly property bool side: (slot?.sideChars ?? 0) > 0 && slot.sideText === false
    readonly property bool counting: count > 0 && side
    readonly property bool marking: glyph !== ""
    visible: dot || counting || marking
    z: 1
    // (a count's size from its digits' ink, up and down too: a text line's height leaves room below
    // the digits, so they'd sit high)
    width: marking ? Math.ceil(ink.inkRect.width) + Theme.px(2) : counting ? Math.max(Math.ceil(ink.inkRect.width) + 2 * Theme.px(3), height) : Theme.px(6)
    height: marking ? Math.ceil(ink.inkRect.height) + Theme.px(2) : counting ? Math.ceil(ink.inkRect.height) + 2 * Theme.px(2) : Theme.px(6)
    // over the corner: from half its height in, out sideways (a longer count grows away from the
    // glyph), kept inside the row (a side bar's glyph is centred across it); upwards a third (a count:
    // more, its number over the glyph's top, not its middle), from the glyph's ink, not its box
    readonly property real room: slot && (slot.sideChars ?? 0) > 0 ? parent.width + (slot.width - parent.width) / 2 - Theme.px(1) : Infinity
    x: Math.round(Math.min(parent.width - height / 2, room - width))
    // …but not past the pill's top (the card clips there): where the glyph is in its slot
    readonly property real above: { parent.y; parent.parent?.y; return slot ? parent.mapToItem(slot, 0, 0).y : Infinity }
    y: Math.round(Math.max(Theme.px(1) - above,
                           (parent.height - (parent.contentHeight ?? parent.height)) / 2 - height * (counting ? 0.6 : 1 / 3)))
    Rectangle {
        visible: !b.marking
        anchors.fill: parent
        radius: height / 2
        color: b.color
        border.width: 1; border.color: Theme.bgSolid
    }
    // (a plain Text placed by its digits' ink, measured here with the bold it's drawn in)
    TextMetrics { id: measure; font: ink.font; text: ink.text }
    Text {
        id: ink
        readonly property rect inkRect: measure.tightBoundingRect
        visible: b.counting || b.marking
        // centred by its ink both ways: a single digit's ink isn't in the middle of its advance
        // (a lone 1: by its stem, the flag left of it is ink the eye doesn't centre on)
        x: Math.floor((b.width - inkRect.width) / 2 - inkRect.x - (text === "1" ? inkRect.width / 4 : 0))
        y: Math.round((b.height - inkRect.height) / 2 - (baselineOffset + inkRect.y))
        text: b.marking ? b.glyph : b.count > 99 ? "99+" : String(b.count)
        color: b.marking ? b.color : Theme.bgSolid
        font.family: Theme.font; font.pixelSize: b.marking ? Theme.px(7) : Theme.fs("tiny"); font.bold: !b.marking
    }
}
