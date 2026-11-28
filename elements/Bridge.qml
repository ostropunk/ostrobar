import QtQuick
import QtQuick.Shapes

// The bridge that joins a box to a card opened below the bar (clock, mail client, launcher):
// a neck with concave corners that flare out into the box's bottom edge (top) and into the
// card's top edge (bottom), where the card's border carries on up the flares.
//
// Place it in the same parent as the box, give it the neck's left edge (`neckX`) and width,
// and put the card at y = Theme.pillHeight + gap. To make the top flares end exactly at the
// box's corners (square them off while the card is open), inset the neck by `flareTop` on
// each side: neckX = box.x + flareTop, neckWidth = box.width - 2 * flareTop.
Shape {
    id: bridge
    property real neckX: 0              // the neck's left edge, in the parent's coordinates
    property real neckWidth: 0
    property int gap: Theme.panelGap    // box bottom → card top
    property int flareTop: Theme.flareTop
    property int flareBottom: Theme.flareBottom
    readonly property alias hovered: hover.hovered
    // the neck at the box's own edge: instead of a squared box corner and a curve from it (a point
    // where they meet), the box's side runs on down and turns into the neck in an S
    property bool smoothLeft: false
    property bool smoothRight: false
    property real boxRadius: Theme.radius
    readonly property real sH: boxRadius + flareTop              // the S's height
    readonly property real k: 0.5523                             // a quarter circle as a cubic

    x: neckX - flareBottom
    y: Theme.pillHeight - 1
    width: neckWidth + 2 * flareBottom
    height: gap + Theme.px(3)
    preferredRendererType: Shape.CurveRenderer
    HoverHandler { id: hover }

    // in the shape's own coordinates
    readonly property real l: flareBottom               // the neck's left edge
    readonly property real r: flareBottom + neckWidth   // …and right edge
    readonly property real t: 1                         // box bottom
    readonly property real b: gap + 1                   // card top

    ShapePath {
        fillColor: Theme.bg
        strokeColor: "transparent"
        startX: bridge.l - bridge.flareTop; startY: bridge.smoothLeft ? bridge.t - bridge.boxRadius : 0
        PathLine { x: bridge.l - bridge.flareTop; y: bridge.smoothLeft ? bridge.t - bridge.boxRadius : bridge.t }
        PathCubic {   // into the neck: a quarter circle, or the S from the box's side
            control1X: bridge.l - bridge.flareTop + (bridge.smoothLeft ? 0 : bridge.k * bridge.flareTop)
            control1Y: bridge.smoothLeft ? bridge.t - bridge.boxRadius + 0.6 * bridge.sH : bridge.t
            control2X: bridge.l
            control2Y: bridge.t + bridge.flareTop - (bridge.smoothLeft ? 0.6 * bridge.sH : bridge.k * bridge.flareTop)
            x: bridge.l; y: bridge.t + bridge.flareTop
        }
        PathLine { x: bridge.l; y: bridge.b - bridge.flareBottom }
        PathArc { x: bridge.l - bridge.flareBottom; y: bridge.b; radiusX: bridge.flareBottom; radiusY: bridge.flareBottom }
        PathLine { x: bridge.l - bridge.flareBottom; y: bridge.b + 2 }   // over the card's top border
        PathLine { x: bridge.r + bridge.flareBottom; y: bridge.b + 2 }
        PathLine { x: bridge.r + bridge.flareBottom; y: bridge.b }
        PathArc { x: bridge.r; y: bridge.b - bridge.flareBottom; radiusX: bridge.flareBottom; radiusY: bridge.flareBottom }
        PathLine { x: bridge.r; y: bridge.t + bridge.flareTop }
        PathCubic {
            control1X: bridge.r
            control1Y: bridge.t + bridge.flareTop - (bridge.smoothRight ? 0.6 * bridge.sH : bridge.k * bridge.flareTop)
            control2X: bridge.r + bridge.flareTop - (bridge.smoothRight ? 0 : bridge.k * bridge.flareTop)
            control2Y: bridge.smoothRight ? bridge.t - bridge.boxRadius + 0.6 * bridge.sH : bridge.t
            x: bridge.r + bridge.flareTop; y: bridge.smoothRight ? bridge.t - bridge.boxRadius : bridge.t
        }
        PathLine { x: bridge.r + bridge.flareTop; y: 0 }
        PathLine { x: bridge.l - bridge.flareTop; y: 0 }   // (an S's top: straight up the box's side)
    }
    // the card's border carries on up the flares
    ShapePath {
        fillColor: "transparent"
        strokeColor: Theme.border
        strokeWidth: 1
        startX: bridge.l - bridge.flareBottom - 0.5; startY: bridge.b + 0.5
        PathArc { x: bridge.l - 0.5; y: bridge.b - bridge.flareBottom; radiusX: bridge.flareBottom + 0.5; radiusY: bridge.flareBottom + 0.5; direction: PathArc.Counterclockwise }
    }
    ShapePath {
        fillColor: "transparent"
        strokeColor: Theme.border
        strokeWidth: 1
        startX: bridge.r + bridge.flareBottom + 0.5; startY: bridge.b + 0.5
        PathArc { x: bridge.r + 0.5; y: bridge.b - bridge.flareBottom; radiusX: bridge.flareBottom + 0.5; radiusY: bridge.flareBottom + 0.5 }
    }
}
