import QtQuick

// ⏸ as two bars on whole pixels, so it's exactly centred wherever it's placed
// (the Nerd Font pause glyph is drawn off-centre inside its box).
Item {
    id: bars
    property int size: Theme.px(14)                       // roughly the font size it replaces
    property color color: Theme.text
    readonly property int barW: Math.max(2, Math.round(size * 0.26))
    readonly property int gap: Math.max(2, Math.round(size * 0.24))
    width: barW * 2 + gap
    height: Math.round(size * 0.8)
    Rectangle { width: bars.barW; height: bars.height; radius: Theme.px(1); color: bars.color }
    Rectangle { x: bars.barW + bars.gap; width: bars.barW; height: bars.height; radius: Theme.px(1); color: bars.color }
}
