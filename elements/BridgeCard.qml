import QtQuick

// A panel under the bar, joined by a Bridge to the box (or the pill of it) it opens from:
// the mail client, the launcher, the clock's calendar. Place it at the box's top-left, in the
// box's coordinates; it draws the bridge under the neck and the panel below.
//
//   align   "center" : centred under the neck      "left"  : left edges line up
//           "right"  : right edges line up         "box"  : centred under the whole box
//           "bar"    : centred under the whole bar
//           "screen" : centred under the whole bar, on its own: no bridge (it isn't the pill's)
// The bridge never sticks out past the box: give it the box's edges (`minX`/`maxX`) and its top
// flares stay inside them — where the neck reaches an edge it's inset by the flare, so the flare
// ends exactly at the box's (then square) bottom corner.
//   Always kept `margin` inside the window. `windowX` is the box's x in the window, which is
//   what "bar" and keeping it on screen need.
//
// The state comes from the owner (`open`); the panel reports hover and keys back.
Item {
    id: bc
    property bool open: false
    property var window: null
    property real windowX: 0
    property real neckX: 0
    property real neckWidth: 0
    property real minX: -1e6                // the box's left and right edges
    property real maxX: 1e6
    readonly property real neckLeft: Math.max(neckX, minX + bridge.flareTop)
    readonly property real neckRight: Math.min(neckX + neckWidth, maxX - bridge.flareTop)
    readonly property bool atLeftEdge: neckX <= minX + bridge.flareTop
    readonly property bool atRightEdge: neckX + neckWidth >= maxX - bridge.flareTop
    property real boxRadius: Theme.radius    // the box's corners, for the bridge's S at its edge
    property int panelWidth: 0
    property int panelHeight: 0
    property string align: "center"
    property int gap: Theme.panelGap
    property int margin: Theme.panelMargin
    property bool flipped: false            // on a bottom bar: the content turned back the right way up

    readonly property alias bridge: bridge
    readonly property bool joined: align !== "screen"   // a bridge to the box
    readonly property alias panel: panel
    readonly property bool hovered: (joined && bridge.hovered) || panelHover.hovered
    // the bottom of the panel once open (not animated), in the box's coordinates
    readonly property real reach: open ? panel.y + panelHeight : 0
    default property alias content: body.data
    signal keyPressed(var event)
    readonly property bool gone: !panel.visible     // closed, and faded out
    function takeFocus() { panel.forceActiveFocus() }

    Bridge {
        id: bridge
        z: 1
        visible: panel.visible && bc.joined
        opacity: panel.opacity
        neckX: bc.neckLeft
        neckWidth: Math.max(0, bc.neckRight - bc.neckLeft)
        gap: bc.gap
        smoothLeft: bc.atLeftEdge
        smoothRight: bc.atRightEdge
        boxRadius: bc.boxRadius
    }

    Rectangle {
        id: panel
        z: 0     // under the bridge, which covers its top border where they meet
        readonly property real wanted: bc.align === "bar" || bc.align === "screen" ? Math.round(((bc.window?.width ?? 0) - width) / 2) - bc.windowX
                                     : bc.align === "left" ? bc.neckX
                                     : bc.align === "right" ? bc.neckX + bc.neckWidth - width
                                     : bc.align === "box" ? Math.round((bc.minX + bc.maxX - width) / 2)
                                     : Math.round(bc.neckX + (bc.neckWidth - width) / 2)
        x: Math.max(bc.margin - bc.windowX,
                    Math.min((bc.window?.width ?? 1e6) - width - bc.margin - bc.windowX, wanted))
        y: Theme.pillHeight + bc.gap
        width: bc.panelWidth
        height: bc.panelHeight
        Behavior on width  { enabled: panel.visible; NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        Behavior on height { enabled: panel.visible; NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        radius: Theme.cardRadius
        color: Theme.bg
        border.width: Theme.px(1); border.color: Theme.border
        opacity: bc.open ? 1 : 0
        visible: opacity > 0 || bc.open     // visible at once, so it can take focus
        Behavior on opacity { NumberAnimation { duration: Theme.ms(bc.open ? 180 : 80) } }
        clip: true

        focus: true
        Keys.onPressed: e => bc.keyPressed(e)
        // clicks on empty parts of the panel give the keyboard back to its shortcuts
        MouseArea { anchors.fill: parent; onClicked: panel.forceActiveFocus() }
        HoverHandler { id: panelHover }

        Item {
            id: body
            anchors.fill: parent
            transform: Scale { origin.y: body.height / 2; yScale: bc.flipped ? -1 : 1 }
        }
    }
}
