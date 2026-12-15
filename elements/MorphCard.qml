import QtQuick

// A box in the bar that grows into a card when it opens (weather, Bluetooth, sound, SL, …).
// The box stays at the card's top edge; which way the card grows is `grow` (a card that would reach
// past the screen's edge rests against it instead and grows out of its tabs: PillBox.slide, `tabsAt`):
//   "left"   : the right edge stays put (the right-hand side of the bar)
//   "right"  : the left edge stays put (the left-hand side)
//   "center" : equally both ways, the box stays centred on top. The widget's bounds grow both
//              ways too, so its parent must keep it centred (like the clock in Bar.qml), not a
//              Row, which would push the box sideways.
// It only draws and animates: the owner (PillBox) sets `open` and handles the toggleRequested
// (left click on empty space) and dismissRequested (Esc) signals.
//
//   MorphCard {
//       open: …; grow: "left"
//       boxWidth: …; cardWidth: 430; cardHeight: 300
//       strip: Row { … }      // the pills, at the edge that stays put
//       Item { … }             // the card's content, fading in as it opens
//   }
//
// The bounds of this item are the open card's final size (not animated): a pointer that's
// ahead of the opening animation still counts as inside, and Qt only delivers hover to
// children inside their parent's bounds — so the owner's size must follow it too.
Item {
    id: mc
    property bool open: false
    property int boxWidth: 0
    property int cardWidth: 0
    property int cardHeight: 0
    property string grow: "left"            // "left", "right" or "center", see above
    // ≥ 0: where the strip sits along the open card's top instead (the card moved to stay on the
    // screen, its tabs where they were: PillBox.slide). Such a card grows out of its tabs, both edges
    // at once, so the tabs stay put and are inside it all the way (from its far edge, it didn't reach
    // them at first and the tabs were drawn at its growing edge for a moment)
    property real tabsAt: -1
    readonly property bool slid: open && tabsAt >= 0
    // how far the card has opened, 0 … 1 (its animated width)
    readonly property real grown: cardWidth > boxWidth ? Math.max(0, Math.min(1, (card.width - boxWidth) / (cardWidth - boxWidth))) : 1
    // x of something `inner` wide inside something `outer` wide, by the grow direction
    function place(outer, inner) {
        return grow === "right" ? 0 : grow === "center" ? Math.round((outer - inner) / 2) : outer - inner;
    }
    property color color: Theme.bg         // e.g. a muted tint on the closed box
    // square bottom corners: where a bridge flares out of the box's edge (PillBox)
    property bool squareBottomLeft: false
    property bool squareBottomRight: false
    property int acceptedButtons: Qt.LeftButton
    // on a bottom bar (drawn upside down, Bar.qml): what has to read the right way up is turned back
    property bool flipped: false
    property int pillThick: Theme.pillHeight    // its strip's thickness (a side bar's pills are thicker)
    // closed, a pill of the strip reaching out of it (folded out beside a side bar, CardPill.folded):
    // not clipped to the strip then, and its bounds that far too (hover reaches only what's inside
    // them, see above: else the pointer moving onto the fold leaves the pill)
    property bool stripOverflows: false
    property real stripReach: 0
    // the content's own flip: as the strip's, except on a side bar, where the owner turns it upright
    // itself (PillBox: its view keeps its own width and height there)
    property bool bodyFlipped: flipped
    // ── beside a side bar (PillBox, turned): the strip stays the bar's own box, closed, and the card is a
    // frame of its own beside it, `besideGap` away: along the strip from `besideAt` (its pill's place,
    // kept on the screen), `cardWidth` long. It grows out of its pill (`besideFrom`, `besidePill` long).
    // The item's bounds take in strip and frame both (hover and the bar's input reach only that far) ──
    property bool beside: false
    property real besideAt: 0
    property real besideFrom: 0
    property real besidePill: 0
    property real besideGap: 0
    property color frameColor: color
    // where the strip starts in this item: past what the frame reaches before it (the owner puts this
    // item that much before the strip: x = -stripAt)
    // (kept while the frame shrinks back, so nothing jumps as it closes)
    readonly property bool besideShown: beside && (open || besideFrame.height > 0.5)
    readonly property real stripAt: besideShown ? Math.max(0, -Math.min(besideAt, besideFrom)) : 0
    // the card's frame on show: the beside one, else the card itself
    readonly property Item frame: beside ? besideFrame : card
    // keys while the card has focus; Esc closes unless the widget accepts it first
    signal keyPressed(var event)
    // a click on the card's empty space; left pins/unpins unless the widget handles it
    signal clicked(var mouse)
    signal dismissRequested()   // Esc (unless a keyPressed handler took it)
    signal toggleRequested()    // left click on empty space (unless a clicked handler took it)
    readonly property alias hovered: hover.hovered
    property bool lit: false                // outlined in the accent colour (keyboard navigation is on it)
    property int litLeft: 0                 // …only from here to litRight from the right (a morphing pill's card, CardPill.morph)
    property int litRight: 0

    // closed, and nothing of the card left: shrunk back, its content faded (the height alone: the box's
    // width also follows its pills while it's closed)
    readonly property bool gone: !open && card.height === pillThick && !body.visible && !side.visible && !besideFrame.visible

    readonly property alias card: card
    property alias strip: stripSlot.data
    default property alias content: body.data

    width: beside ? (besideShown ? Math.max(stripAt + boxWidth, stripAt + besideAt + cardWidth) : boxWidth)
         : open ? cardWidth : boxWidth
    height: besideShown ? pillThick + besideGap + Math.max(besideFrame.height, open ? cardHeight : 0)
          : open && !beside ? cardHeight : Math.max(mc.pillThick, stripOverflows ? stripReach : 0)
    HoverHandler { id: hover }

    Rectangle {
        id: card
        // (beside: the strip alone, as closed)
        readonly property bool opened: mc.open && !mc.beside
        width: opened ? mc.cardWidth : mc.boxWidth
        height: opened ? mc.cardHeight : mc.pillThick
        x: mc.beside ? mc.stripAt : mc.slid ? Math.round(mc.tabsAt * (1 - mc.grown)) : mc.place(mc.width, width)
        radius: opened ? Theme.cardRadius : Theme.radius
        bottomLeftRadius: mc.squareBottomLeft ? 0 : radius
        bottomRightRadius: mc.squareBottomRight ? 0 : radius
        color: mc.color
        border.width: opened ? 1 : 0
        border.color: Theme.border
        clip: opened || !mc.stripOverflows
        Behavior on width  { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        Behavior on height { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        Behavior on radius { NumberAnimation { duration: Theme.anim } }
        Behavior on color  { ColorAnimation { duration: Theme.ms(150) } }

        focus: true
        Keys.onPressed: e => {
            mc.keyPressed(e);
            if (!e.accepted && e.key === Qt.Key_Escape) {
                mc.dismissRequested();
                e.accepted = true;
            }
        }

        // click anywhere not interactive: pin open / close
        MouseArea {
            anchors.fill: parent
            acceptedButtons: mc.acceptedButtons
            cursorShape: Qt.PointingHandCursor
            onClicked: m => {
                m.accepted = false;      // a handler of `clicked` sets this to take the click
                mc.clicked(m);
                if (m.accepted || m.button !== Qt.LeftButton) return;
                mc.toggleRequested();
            }
        }

        // beside a morphing pill's card (litLeft/litRight: the other tabs' room), the tabs' colour runs on
        // down the card and fades into the card's own, so the tabs don't end in a step of colour
        Rectangle {
            id: side
            // (kept while the card closes: the room goes to 0 at once, the card shrinks after)
            property int w: 0
            readonly property int now: mc.litLeft > 0 ? mc.litLeft : mc.litRight
            readonly property bool onLeft: mc.litLeft > 0 || (mc.litRight === 0 && keptLeft)
            property bool keptLeft: true
            onNowChanged: if (now > 0) { w = now; keptLeft = mc.litLeft > 0 }
            opacity: mc.open && now > 0 ? 1 : 0
            visible: opacity > 0 && w > 0
            Behavior on opacity { NumberAnimation { duration: Theme.ms(mc.open && side.now > 0 ? 200 : 120) } }
            // inside the card's border, rounded like it on the card's own edge
            x: stripSlot.x + (onLeft ? 1 : mc.boxWidth - w)
            y: 1
            width: w - 1
            height: card.height - 2
            topLeftRadius: onLeft ? card.radius - 1 : 0; bottomLeftRadius: onLeft ? card.radius - 1 : 0
            topRightRadius: onLeft ? 0 : card.radius - 1; bottomRightRadius: onLeft ? 0 : card.radius - 1
            // (no flip of its own: on the bottom edge the whole box is mirrored, and so is this)
            gradient: Gradient {
                GradientStop { position: 0.0; color: Theme.bgRaised }
                GradientStop { position: Math.min(1, mc.pillThick / Math.max(1, side.height)); color: Theme.bgRaised }
                GradientStop { position: 1.0; color: mc.color }
            }
        }

        // the pills, at the edge that stays put (or in the middle)
        Item {
            id: stripSlot
            x: mc.beside ? 0 : mc.slid ? mc.tabsAt - card.x : mc.place(card.width, mc.boxWidth)
            width: mc.boxWidth
            height: mc.pillThick
            transform: Scale { origin.y: stripSlot.height / 2; yScale: mc.flipped ? -1 : 1 }
        }

        // the card's content, fading in as it opens
        Item {
            id: body
            parent: mc.beside ? besideFrame : card
            x: mc.beside ? 0 : mc.slid ? -card.x : mc.place(card.width, mc.cardWidth)
            width: mc.cardWidth
            height: mc.cardHeight
            transform: Scale { origin.y: body.height / 2; yScale: mc.bodyFlipped ? -1 : 1 }
            opacity: mc.open ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: Theme.ms(mc.open ? 200 : 80) } }
        }
    }
    Rectangle {     // (beside) the card's frame, beside the strip; closed, it shrinks back into its pill
        id: besideFrame
        visible: mc.beside && height > 0.5
        x: mc.stripAt + (mc.open ? mc.besideAt : mc.besideFrom)
        y: mc.pillThick + mc.besideGap
        width: mc.open ? mc.cardWidth : mc.besidePill
        height: mc.open ? mc.cardHeight : 0
        radius: Theme.cardRadius
        color: mc.frameColor
        border.width: 1; border.color: Theme.border
        clip: true
        Behavior on x { enabled: mc.beside; NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        Behavior on width { enabled: mc.beside; NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        Behavior on height { enabled: mc.beside; NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
        MouseArea {     // (its empty space: as the card's)
            anchors.fill: parent
            acceptedButtons: mc.acceptedButtons
            cursorShape: Qt.PointingHandCursor
            onClicked: m => {
                m.accepted = false;
                mc.clicked(m);
                if (m.accepted || m.button !== Qt.LeftButton) return;
                mc.toggleRequested();
            }
        }
    }
    // keyboard navigation is here (lit): an outline drawn over the card, since its own border lies
    // under the tabs; where a panel's bridge joins the box, the bridge covers it
    Rectangle {
        visible: mc.lit
        x: mc.frame.x + mc.litLeft; y: mc.frame.y; width: mc.frame.width - mc.litLeft - mc.litRight; height: mc.frame.height
        topLeftRadius: mc.litLeft > 0 ? 0 : mc.frame.radius; topRightRadius: mc.litRight > 0 ? 0 : mc.frame.radius
        bottomLeftRadius: mc.litLeft > 0 ? mc.frame.radius : mc.frame.bottomLeftRadius
        bottomRightRadius: mc.litRight > 0 ? mc.frame.radius : mc.frame.bottomRightRadius
        color: "transparent"
        border.width: Theme.px(2); border.color: Theme.accent
    }
}
