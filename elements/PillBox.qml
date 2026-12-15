import QtQuick
import QtQuick.Shapes

// One box in the bar: pills laid out in a row. Two kinds of pill:
//   ButtonPill: a button (a special workspace, an app); nothing opens from it
//   CardPill  : opens a view on hover and on click (see CardPill.qml)
// The pills are self-contained, so any of them can go in any box, in any order.
// At most one pill is open. A view shown as a card grows out of the whole box (`grow`), with
// every pill as a tab along its top; a view shown as a panel opens under the bar, joined by a
// bridge to its own pill. A pinned (clicked) pill stays open while you hover the others;
// clicking another pill switches to it.
//
//   PillBox {
//       window: win
//       x: …; y: 5            (anywhere in the window: it works out its own window position)
//       grow: "left"          (which way a card grows; keep the opposite edge where it is)
//       LauncherPill {}
//       NotificationPill {}
//   }
//
// The bar window it lives in (Bar.qml) can coordinate all boxes; if it has these, they're used:
//   registerBox(g) / unregisterBox(g) : the bar keeps the list (input mask, keyboard, height)
//   boxOpened(g)  : something in g opened — the bar closes the other cards
//   blocksHover(g)  : true while something else is pinned (hovering doesn't open)
//   anyCardOpen     : any card at all is open (popups wait)
Item {
    id: box
    required property var window
    property bool blocked: window?.blocksHover ? window.blocksHover(box) : false
    property string grow: "right"           // which way a card grows (MorphCard.grow), as it would like
    // A card that would reach past the screen's edge (less the panel margin) rests against it instead
    // and grows the other way from there: the card moves by `slide`, its tabs stay where they were
    // (the strip moves back inside it, tabsX). Worked out as a card opens (slideFor); 0 while closed.
    property real slide: 0
    function prefTabsX(w) { return grow === "right" ? 0 : grow === "left" ? w - row.width : Math.round((w - row.width) / 2) }
    // where something w wide that would like to start at `left` (in the window) goes to stay on the
    // screen: against the edge it would reach past (less the panel margin), or centred when it's
    // wider than that. Cards (slideFor) and a pill's popups (the bell's) both keep to it
    function onScreen(left, w) {
        const W = window?.along ?? 0, m = Theme.panelMargin;
        if (!W) return left;
        return w > W - 2 * m ? Math.round((W - w) / 2) : Math.max(m, Math.min(W - m - w, left));
    }
    function slideFor(pill) {
        // (along the bar: beside a side bar that's the view's height, as cardWidthFinal)
        const w = Math.max(row.width, turned ? pill.viewHeight : pill.morphing ? pill.viewWidth + row.width - pill.width : pill.viewWidth);
        if (!(window?.along)) return 0;
        // where the tabs are on the screen, and where the card would be: the box's own place in the
        // window (it never moves as its card opens). Not the tab row's: inside the card it shifts
        // while an overlaid card opens, which slid the card ~its width the wrong way
        const tabsAt = windowX;
        const left = tabsAt - prefTabsX(w);
        return Math.round(onScreen(left, w) - left);
    }
    // ── a side bar: the card beside the bar (MorphCard.beside), not round the box. Along the bar it
    // starts at its pill's top and grows down; in the bar's last section it ends at the pill's bottom
    // and grows up. Where that would reach past the screen's end (less the panel margin) it rests
    // against it and comes back into the screen instead, its size kept (onScreen). The end at its pill
    // has no such margin: the bar's outermost pills can be nearer the screen's end than that ──
    readonly property bool beside: turned
    readonly property bool besideUp: beside && (window?.sectionOf ? window.sectionOf(box) === "end" : grow === "left")
    // where it starts along the strip (the box's own coordinates), for the pill it shows
    readonly property real besideAt: {
        const p = cardPill;
        if (!beside || !p) return 0;
        const w = p.viewHeight, want = besideUp ? p.x + p.width - w : p.x;
        const at = windowX + want, m = Theme.panelMargin;
        const fits = besideUp ? at >= m : at + w <= (window?.along ?? 0) - m;
        return fits ? want : onScreen(at, w) - windowX;
    }
    property color color: Theme.bgSolid    // the closed box (e.g. a muted tint); shown as see-through as the look's opacity
    // on a bottom bar (Bar.qml draws it upside down): the pills, cards and panels turn back upright
    readonly property bool flipped: window?.flipped ?? false
    // on a side bar (Bar.qml lays it on its side, x↔y): the pills' tabs and the cards' views turn back
    // upright where they're drawn (CardPill / ButtonPill, cardBody below); its pills are as thick as it
    readonly property bool turned: window?.vertical ?? false
    readonly property int pillThick: window?.pillThick ?? Theme.pillHeight
    // what turns something `w` wide (across the bar) back upright on a side bar, the identity elsewhere:
    // the left bar's stage is x↔y (so is this), the right one's mirrored too. A pill's tab slot, a card's
    // body, a pill's own square drawing (the lock key's keycap) use it
    function uprightMatrix(w) {
        return window?.edge === "left" ? Qt.matrix4x4(0, 1, 0, 0,  1, 0, 0, 0,  0, 0, 1, 0,  0, 0, 0, 1)
             : window?.edge === "right" ? Qt.matrix4x4(0, 1, 0, 0,  -1, 0, 0, w,  0, 0, 1, 0,  0, 0, 0, 1)
             : Qt.matrix4x4();
    }
    signal clicked(var mouse)               // on the card/box background (any button); left pins unless accepted
    default property alias pills: row.data

    // this box's position in the window (panels stay on screen, the bar's input mask)
    readonly property real windowX: { let v = 0; for (let it = box; it; it = it.parent) v += it.x; return v }
    readonly property real windowY: { let v = 0; for (let it = box; it; it = it.parent) v += it.y; return v }

    readonly property var cardPills: { row.children; return [...row.children].filter(c => c.peek !== undefined) }
    readonly property Item pillRow: row     // (the keyboard navigation finds the button pills in it, nested ones too)
    readonly property var current: cardPills.find(s => s.mode !== 0) ?? null
    readonly property var pinnedPill: current && current.mode === 2 ? current : null
    readonly property bool open: current !== null
    readonly property bool pinned: pinnedPill !== null
    readonly property bool cardShown: current !== null && current.styleFor(current.mode) === "card"
    readonly property bool panelShown: current !== null && current.styleFor(current.mode) === "panel"
    // what was open has finished closing (CardPill.gone)
    readonly property bool viewsGone: mc.gone && bc.gone
    // keyboard: a pinned view, a peek that takes it (exclusively, no grab: leaving must still be
    // noticed), or a pill that needs it anyway
    readonly property bool wantsExclusive: current !== null && ((current.mode === 1 && current.peekKeyboard)
                                                                || (current.mode === 2 && current.reclaimingKeyboard))
                                           || (popupClaim && !popupsOut)
    // a popup's text field just opened (the bell's reply box: CardPill.claimKeyboard): its window takes
    // the keyboard for a moment, as the click that opened it came while it didn't have it
    readonly property bool popupClaim: cardPills.some(s => s.needsKeyboard && s.reclaimingKeyboard && !s.open)
    readonly property bool popupWantsKeyboard: cardPills.some(s => s.needsKeyboard && !s.open)
    // (none while a pill has a window of its own up, a file picker: that window gets the keyboard)
    readonly property bool wantsKeyboard: !(pinnedPill && pinnedPill.grabPaused)
                                          && (pinned || wantsExclusive || cardPills.some(s => s.needsKeyboard))
    // a card opened with the mouse: Tab, Shift+Tab or an arrow its pill doesn't use itself starts the
    // keyboard navigation in that card, from where you are in it (BarNav.navFromMouse): the keys move
    // from the mouse to the keyboard without a step between
    function keyToNav(e) {
        if (e.accepted || !pinned || !window || window.navActive || typeof window.navFromMouse !== "function") return;
        if (e.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) return;
        const keys = [Qt.Key_Tab, Qt.Key_Backtab, Qt.Key_Up, Qt.Key_Down, Qt.Key_Left, Qt.Key_Right];
        if (!keys.includes(e.key)) return;
        window.navFromMouse(e.key);
        e.accepted = true;
    }
    // the pill last shown in the card / the panel: its view stays up while that fades out
    property var cardPill: null
    property var panelPill: null

    // ── the room beside a card that grew out of its pill (CardPill.morph) ──
    // The tabs between the box's edge and that pill sit beside the card, not on it: the column under
    // them, from the bar down the card, is theirs. The card's frame fades their colour down it
    // (MorphCard), the keyboard outline leaves it out, and a pill may use its own part: sideRoomOf().
    readonly property var sideCard: cardShown && current.morphing && grow !== "center" ? current : null
    readonly property real sideBefore: sideCard && grow === "right" ? sideCard.x : 0      // (row px left of it)
    readonly property real sideAfter: sideCard && grow === "left" ? row.width - sideCard.x - sideCard.width : 0
    // (kept while the card shrinks back, so what's in the room can follow it home)
    property var lastSideCard: null
    onSideCardChanged: if (sideCard) lastSideCard = sideCard
    onCurrentChanged: if (current && current !== sideCard) lastSideCard = null
    // A pill's room beside such a card, or null: { height (the card's, live), cardSide ("left"/"right":
    // where the card is), adjacent (right next to it), mode (the card's: 1 peek, 2 full; 0 closing),
    // open (false while it shrinks back), flipped (bottom edge: the room reaches up) }. Any pill
    // can ask; none needs to know which pill the card is.
    function sideRoomOf(pill) {
        const c = sideCard ?? (lastSideCard && mc.card.height > pillThick + 0.5 ? lastSideCard : null);
        if (!c || !pill || pill === c) return null;
        const toRight = grow === "right";
        const gap = toRight ? c.x - (pill.x + pill.width) : pill.x - (c.x + c.width);
        if (gap < -0.5) return null;            // on the side the card grows over: no room there
        return { height: mc.card.height, cardSide: toRight ? "right" : "left", adjacent: gap < 0.5,
                 mode: sideCard ? c.mode : 0, open: sideCard !== null, flipped: flipped };
    }

    readonly property int tabsWidth: row.width
    // the card's top row beside the tabs, free for a view's own header (card coordinates, once open):
    // left of the tabs when it grew leftwards, else right of them
    // (a morphing pill's view is its own part of the card: the other tabs come on top)
    // (beside a side bar the card is on its side in the bar's stage: along the bar its view's height)
    readonly property int cardWidthFinal: Math.max(row.width, !cardPill ? 0 : turned ? cardPill.viewHeight : cardPill.morphing
                                                   ? cardPill.viewWidth + row.width - cardPill.width : cardPill.viewWidth)
    // where the tabs sit along the open card's top: by `grow`, less the slide that keeps it on the screen
    readonly property real tabsX: prefTabsX(cardWidthFinal) - (cardShown ? slide : 0)
    // the header: the wider side of the tabs (right of them while there's as much room)
    readonly property bool headerOnLeft: tabsX > cardWidthFinal - tabsX - row.width
    // (beside a side bar the tabs are a column beside the card, not along its top: the whole width)
    readonly property real headerLeft: turned ? 0 : headerOnLeft ? 0 : tabsX + row.width
    readonly property real headerRight: turned ? (cardPill?.viewWidth ?? 0) : headerOnLeft ? tabsX : cardWidthFinal
    readonly property real cardRadius: mc.card.radius
    readonly property bool cardHovered: mc.hovered
    readonly property bool panelHovered: bc.hovered
    // for the bar: the areas that take input, and how far down it reaches (window height)
    readonly property alias card: mc
    readonly property Item bridge: bc.bridge
    readonly property Item panel: bc.panel
    readonly property Item popups: popupLayer
    // the popups in the bar's popup window (Bar.popupWindow; Captures.qml), else in this box
    readonly property var popupWindow: window?.popupWindow ?? null
    readonly property bool popupsOut: popupWindow !== null
    readonly property real popupTop: pillThick + Theme.px(6)       // under the tabs (beside them on a side bar)
    // a side bar: where along it the popups start (by their pill, kept on the screen: place())
    property real popupAlong: 0
    // …and where that is in a popup window of their own (as the bar's: the side bar's turn, mapped)
    readonly property rect popupOutRect: turned && popupsOut && window?.mapRect
        ? window.mapRect(windowX + popupAlong, windowY + popupTop, popupLayer.height, popupLayer.width) : Qt.rect(0, 0, 0, 0)
    readonly property real reach: Math.max(mc.open ? (beside ? mc.height : mc.cardHeight) : pillThick, bc.reach,
                                           popupsOut ? 0 : popupLayer.y + (turned ? popupLayer.width : popupLayer.height))

    // an open card is drawn over the other boxes of its row: the box keeps its place and width, so
    // nothing in the bar moves while you hover (pushing them aside made the whole row jump)
    readonly property bool overlay: cardShown
    // (beside a side bar: the strip's, whatever the card reaches: that follows where the box is)
    implicitWidth: overlay || beside ? row.width : mc.width
    implicitHeight: mc.height
    z: open ? 10 : 0           // an open card or panel over its neighbours (and their popups)
    // the card's slide (the bar lays the box out where it always is; this moves it, input included)
    transform: Translate { x: box.cardShown ? box.slide : 0 }
    // nothing to show (an empty tray, no window title): out of the bar row. From the pills'
    // own wish, not their visibility, which follows ours and would keep us hidden for good
    visible: { row.children; return !parked && [...row.children].some(k => k.present === true && !k.yielded) }   // (present: shown, or still shrinking away)
    // a narrow screen (config.json "giveWay", "hide <box or pill>"): the bar moves the whole box to its
    // second row, the one ⋯ opens over the windows (Bar.qml); parked: that row is closed now
    property bool moved: false
    property bool parked: false
    // its pills, in order (for the bar's "giveWay")
    readonly property var boxPills: { row.children; return [...row.children].filter(k => k.shown !== undefined) }
    // ── a pill folded out over the screen beside a side bar (CardPill / ButtonPill `folded`) ──
    // The pointer on the fold is seen here, not in the pill: Qt gives hover only to what's inside its
    // parent's bounds, and the pill, its row and the card stay the strip's size (the box grows with the
    // card's bounds, MorphCard.stripReach). The pill asks (foldWanted: its tab hovered, the keyboard on
    // it); the box holds the fold while the pointer is on the tab or the fold, let go once neither has
    // it after the move is delivered (the tab's leave comes before the fold's enter).
    property Item foldPill: null
    function foldStart(p) { foldPill = p }
    readonly property bool foldKeep: foldPill !== null && (foldPill.foldWanted === true || foldHover.hovered)
    onFoldKeepChanged: if (!foldKeep) Qt.callLater(() => { if (!foldKeep) foldPill = null })
    // where it is in the box: along it, the pill's place; across, from the bar's edge to the fold's end
    readonly property rect foldRect: {
        const f = foldPill;
        if (!f || !f.folded) return Qt.rect(0, 0, 0, 0);
        f.x; f.width;
        const p = f.mapToItem(box, 0, 0);
        return Qt.rect(p.x, p.y, f.width, f.foldLength);
    }
    // the pointer on it: how far across from the bar's edge (-1: not on it); CardPill opens its peek past its tab
    readonly property real foldPointer: foldHover.hovered ? foldHover.point.position.y : -1

    function closeAll() { for (const s of cardPills) s.close() }
    // add a pill made elsewhere (ConfigBox: from config.json): created in the row, then placed
    function addPill(component, props) {
        const pill = component.createObject(row, props ?? {});
        if (pill) place();
        return pill;
    }
    function pillChanged(pill) {
        if (pill.mode === 0) return;
        for (const s of cardPills) if (s !== pill && s.mode !== 0) s.close();
        // from mode itself: this runs in the pill's onModeChanged, before its `style` binding has caught up
        if (pill.styleFor(pill.mode) === "panel") panelPill = pill;
        else { slide = beside ? 0 : slideFor(pill); cardPill = pill }
        if (pill.mode === 2 || pill.peekKeyboard) Qt.callLater(() => focusOn(pill));   // once it's visible
    }
    onOpenChanged: if (open && window?.boxOpened) window.boxOpened(box)
    function focusOn(pill) {
        if (pill.mode === 0) return;
        // (the keyboard navigation holds the keyboard and hands the card the keys it uses: taking the
        // focus here would make a screen reader announce whatever field it lands near, mail's search)
        if (window?.navActive) return;
        // already somewhere in its view (a text field that pinned it): leave it there
        for (let it = mc.card.Window.activeFocusItem; it; it = it.parent)
            if (it === pill.view) return;
        if (pill.focusItem) pill.focusItem.forceActiveFocus();
        else focusCard(pill);
    }
    // the keyboard on the card itself (its keys reach the pill's keyPressed), off whatever in it had it
    function focusCard(pill) {
        if (pill.mode === 0 || window?.navActive) return;
        if (pill.styleFor(pill.mode) === "panel") bc.takeFocus();
        else mc.card.forceActiveFocus();
    }
    Component.onCompleted: { place(); if (window?.registerBox) window.registerBox(box) }
    Component.onDestruction: if (window?.unregisterBox) window.unregisterBox(box)

    // ── tab shapes ──
    // the tabs on show, in order (a Repeater of pills sits in the row too, without a size)
    readonly property var tabs: { row.children; return [...row.children].filter(k => k.visible && k.width > 0 && k.box !== undefined) }
    // a pill can morph (CardPill.morph) at the edge its card grows away from: nothing under its card
    function canMorph(pill) {
        if (turned) return false;
        return grow === "right" ? tabs[tabs.length - 1] === pill : grow === "left" ? tabs[0] === pill : false;
    }
    function sideOf(item) {   // which side of the open card's own pill `item` is on
        const a = tabs.indexOf(current), i = tabs.indexOf(item);
        return a < 0 || i === a ? "" : i < a ? "left" : "right";
    }
    function tabRadius(item, corner) {
        const first = tabs[0] === item, last = tabs[tabs.length - 1] === item;
        if (cardShown && !beside) {   // tabs along the card's top: rounded towards the open pill
            const side = sideOf(item);
            // round where the tabs meet the card's own top corner (at its left or right end)
            return corner === "tl" ? (first && tabsX < 0.5 ? mc.card.radius : 0)
                 : corner === "tr" ? (last && tabsX + row.width > cardWidthFinal - 0.5 ? mc.card.radius : 0)
                 : corner === "bl" ? (side === "right" ? Theme.tabRadius : 0)
                 : corner === "br" ? (side === "left" ? Theme.tabRadius : 0)
                 : 0;
        }
        if (panelShown && bc.joined && item === current && (corner === "bl" || corner === "br")) return 0;   // the bridge flares out here
        return (corner === "tl" || corner === "bl") ? (first ? Theme.radius : 0) : (last ? Theme.radius : 0);
    }

    // ── views: each pill's peek/full goes into the card or the panel, its popup under its tab ──
    function place() {
        for (const k of row.children) if (k.box !== undefined) k.box = box;
        for (const s of cardPills) {
            for (const v of [s.peek, s.full]) {
                if (!v) continue;
                // the view on show goes where its current style says; the other one waits by its own
                const inPanel = () => (s.view === v ? s.style : s.styleFor(v === s.full ? 2 : 1)) === "panel";
                if (s.morph) {   // over its own pill while it can morph, else in the card like any view
                    v.parent = Qt.binding(() => inPanel() ? panelBody : s.morphing ? s.morphArea : cardBody);
                    v.visible = Qt.binding(() => s.view === v && (inPanel() ? box.panelPill === s : s.morphing || box.cardPill === s));
                    continue;
                }
                v.parent = Qt.binding(() => inPanel() ? panelBody : cardBody);
                v.visible = Qt.binding(() => s.view === v && (inPanel() ? box.panelPill === s : box.cardPill === s));
            }
            if (s.popup) {
                s.popup.parent = popupLayer;
                // under its tab, kept on the screen as a card is (onScreen): near an edge (the game
                // bar's bell at the right) it moves in until it fits
                // (on a side bar the layer itself goes along the bar to its pill, kept on the screen, and
                // stands upright beside it: the popup at its left edge)
                const at = () => s.x + row.x + (row.parent ? row.parent.x : 0) + mc.x + mc.card.x;
                s.popup.x = Qt.binding(() => box.turned ? 0 : box.onScreen(box.windowX + at(), s.popup.width) - box.windowX);
                if (box.turned) box.popupAlong = Qt.binding(() => box.onScreen(box.windowX + at(), popupLayer.height) - box.windowX);
            }
        }
    }
    onCardPillsChanged: place()

    // keyboard navigation (BarNav.qml) is on this box's open card or panel: outline it
    readonly property bool lit: (window?.navActive ?? false) && !(window?.navQuiet ?? false)
                                && window.navPill?.box === box && (window.navPill?.open ?? false)

    MorphCard {
        id: mc
        x: box.beside ? -mc.stripAt
         : box.overlay ? (box.grow === "right" ? 0 : box.grow === "left" ? row.width - width : Math.round((row.width - width) / 2)) : 0
        beside: box.beside
        besideAt: box.besideAt
        besideFrom: box.cardPill?.x ?? 0
        besidePill: box.cardPill?.width ?? 0
        besideGap: Theme.boxGap
        frameColor: Theme.see(box.cardPill ? box.cardPill.cardColor : box.color)
        flipped: box.flipped
        bodyFlipped: box.flipped && !box.turned
        pillThick: box.pillThick
        stripOverflows: box.foldRect.height > 0
        stripReach: box.foldRect.y + box.foldRect.height
        lit: box.lit && box.cardShown   // its own frame; a panel is outlined below, with box and bridge
        // a morphing pill's card: only from the pill onwards
        litLeft: box.sideBefore
        litRight: box.sideAfter
        open: box.cardShown
        grow: box.grow
        // moved to stay on the screen: the tabs stay where they are on it all through the animation
        // (box.tabsX along the open card), not at a place counted from the card's growing edge
        tabsAt: box.slide !== 0 ? box.tabsX : -1
        color: Theme.see(box.cardShown && !box.beside ? box.current.cardColor : box.color)
        boxWidth: row.width
        cardWidth: box.beside ? (box.cardPill?.viewHeight ?? 0) : box.cardWidthFinal
        // a view keeps its top row for the box's tabs; on a bottom bar they're at the card's other end
        // (the view itself stays upright): a tab row more there, so its last line isn't under them.
        // A morphing pill places its view itself (CardPill.bodyRect)
        // beside a side bar: away from it, the view's width (the card is beside the box, MorphCard.beside)
        cardHeight: !box.cardPill ? box.pillThick
                  : box.beside ? box.cardPill.viewWidth
                  : box.cardPill.viewHeight + (box.flipped && !box.cardPill.morphing ? Theme.pillHeight : 0)
        strip: Row { id: row; height: box.pillThick }
        // a panel's bridge meeting the box's edge: square that corner
        onToggleRequested: if (box.current) box.current.togglePin()
        onDismissRequested: if (box.current) box.current.close()
        onKeyPressed: e => { if (!KeyMap.grab(e) && box.current) { box.current.keyPressed(e); box.keyToNav(e) } }   // (grab: ⚙'s rebinding)
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
        onClicked: m => {
            box.clicked(m);
            if (!m.accepted && box.current) box.current.cardClicked(m);
        }

        // the views go here. Beside a side bar the card lies on its side in the bar's stage: this turns
        // them upright, their own width and height on the screen
        Item {
            id: cardBody
            width: box.turned ? parent.height : parent.width
            height: box.turned ? parent.width : parent.height
            // stage (x along, y away) ← view (x across the screen, y down it): the left bar's stage is
            // x↔y already (the view x↔y back), the right one's mirrored too
            transform: Matrix4x4 { matrix: box.uprightMatrix(cardBody.width) }
        }
    }
    Item {      // the fold's catcher: the pointer on it (hover over the tab too), a click on the part past the tab
        x: box.foldRect.x; y: box.foldRect.y; width: box.foldRect.width; height: box.foldRect.height
        visible: box.foldRect.height > 0
        z: 11
        HoverHandler { id: foldHover }
        MouseArea {
            y: box.foldPill?.height ?? 0
            width: parent.width; height: Math.max(0, parent.height - y)
            acceptedButtons: box.foldPill?.acceptedButtons ?? Qt.LeftButton
            cursorShape: Qt.PointingHandCursor
            onClicked: m => box.foldPill?.foldClicked(m)
        }
    }

    BridgeCard {
        id: bc
        flipped: box.flipped
        boxRadius: mc.card.radius
        open: box.panelShown && !(box.current?.stepAside ?? false)
        window: box.window
        windowX: box.windowX
        readonly property var pill: box.panelPill
        neckX: pill ? pill.x + row.x + (row.parent ? row.parent.x : 0) + mc.x + mc.card.x : 0
        neckWidth: pill ? pill.width : 0
        minX: row.x + (row.parent ? row.parent.x : 0) + mc.x + mc.card.x
        maxX: minX + row.width
        panelWidth: pill ? pill.viewWidth : 0
        panelHeight: pill ? pill.viewHeight : 0
        align: pill ? pill.panelAlign : "center"
        onKeyPressed: e => {
            if (KeyMap.grab(e) || !box.current) return;     // (grab: ⚙'s rebinding)
            box.current.keyPressed(e);
            if (!e.accepted && e.key === Qt.Key_Escape) { box.current.close(); e.accepted = true }
            box.keyToNav(e);
        }

        Item { id: panelBody; anchors.fill: parent }
    }

    // keyboard navigation on a panel (lit): one outline round box, bridge and panel, as a single
    // path, so it has no joins. It follows the live geometry (the panel growing, the box moving),
    // 1 px in from every edge, where the borders are.
    Shape {
        id: litOutline
        visible: box.lit && box.panelShown && bc.joined
        opacity: bc.panel.opacity
        z: 50
        preferredRendererType: Shape.CurveRenderer
        readonly property real d: 1
        readonly property real bx: mc.card.x
        readonly property real bw: mc.card.width
        readonly property real bh: Theme.pillHeight
        readonly property real br: Math.max(d, mc.card.radius)
        readonly property real nL: bc.neckLeft
        readonly property real nR: bc.neckRight
        readonly property real ft: bc.bridge.flareTop
        readonly property real fb: bc.bridge.flareBottom
        readonly property real px: bc.panel.x
        readonly property real py: bc.panel.y
        readonly property real pw: bc.panel.width
        readonly property real ph: bc.panel.height
        readonly property real pr: Math.max(d, bc.panel.radius)
        // the neck at the box's edge: the box's side turns into it in an S (Bridge.smoothLeft)
        readonly property bool sL: bc.atLeftEdge
        readonly property bool sR: bc.atRightEdge
        readonly property real sH: br + ft
        readonly property real k: 0.5523 * (ft + d)
        ShapePath {
            fillColor: "transparent"
            strokeColor: Theme.accent
            strokeWidth: 2
            joinStyle: ShapePath.RoundJoin
            startX: litOutline.bx + litOutline.br; startY: litOutline.d
            // the box: top, right side, bottom right of the neck
            PathLine { x: litOutline.bx + litOutline.bw - litOutline.br; y: litOutline.d }
            PathArc { x: litOutline.bx + litOutline.bw - litOutline.d; y: litOutline.br; radiusX: litOutline.br - litOutline.d; radiusY: litOutline.br - litOutline.d }
            PathLine { x: litOutline.bx + litOutline.bw - litOutline.d; y: litOutline.bh - litOutline.br }
            // (with an S here: straight on down, the corner and the bottom left out)
            PathArc { x: litOutline.sR ? litOutline.bx + litOutline.bw - litOutline.d : litOutline.bx + litOutline.bw - litOutline.br
                      y: litOutline.sR ? litOutline.bh - litOutline.br : litOutline.bh - litOutline.d
                      radiusX: litOutline.br - litOutline.d; radiusY: litOutline.br - litOutline.d }
            PathLine { x: litOutline.sR ? litOutline.bx + litOutline.bw - litOutline.d : litOutline.nR + litOutline.ft
                       y: litOutline.sR ? litOutline.bh - litOutline.br : litOutline.bh - litOutline.d }
            // the bridge's right side: into the neck (a quarter circle, or the S), down, out into the panel
            PathCubic {
                control1X: litOutline.sR ? litOutline.bx + litOutline.bw - litOutline.d : litOutline.nR + litOutline.ft - litOutline.k
                control1Y: litOutline.sR ? litOutline.bh - litOutline.br + 0.6 * litOutline.sH : litOutline.bh - litOutline.d
                control2X: litOutline.nR - litOutline.d
                control2Y: litOutline.bh + litOutline.ft - (litOutline.sR ? 0.6 * litOutline.sH : litOutline.k)
                x: litOutline.nR - litOutline.d; y: litOutline.bh + litOutline.ft
            }
            PathLine { x: litOutline.nR - litOutline.d; y: litOutline.py - litOutline.fb }
            PathArc { x: litOutline.nR + litOutline.fb; y: litOutline.py + litOutline.d; radiusX: litOutline.fb + litOutline.d; radiusY: litOutline.fb + litOutline.d; direction: PathArc.Counterclockwise }
            // the panel, all round
            PathLine { x: litOutline.px + litOutline.pw - litOutline.pr; y: litOutline.py + litOutline.d }
            PathArc { x: litOutline.px + litOutline.pw - litOutline.d; y: litOutline.py + litOutline.pr; radiusX: litOutline.pr - litOutline.d; radiusY: litOutline.pr - litOutline.d }
            PathLine { x: litOutline.px + litOutline.pw - litOutline.d; y: litOutline.py + litOutline.ph - litOutline.pr }
            PathArc { x: litOutline.px + litOutline.pw - litOutline.pr; y: litOutline.py + litOutline.ph - litOutline.d; radiusX: litOutline.pr - litOutline.d; radiusY: litOutline.pr - litOutline.d }
            PathLine { x: litOutline.px + litOutline.pr; y: litOutline.py + litOutline.ph - litOutline.d }
            PathArc { x: litOutline.px + litOutline.d; y: litOutline.py + litOutline.ph - litOutline.pr; radiusX: litOutline.pr - litOutline.d; radiusY: litOutline.pr - litOutline.d }
            PathLine { x: litOutline.px + litOutline.d; y: litOutline.py + litOutline.pr }
            PathArc { x: litOutline.px + litOutline.pr; y: litOutline.py + litOutline.d; radiusX: litOutline.pr - litOutline.d; radiusY: litOutline.pr - litOutline.d }
            PathLine { x: litOutline.nL - litOutline.fb; y: litOutline.py + litOutline.d }
            // the bridge's left side: up from the panel, the neck, out into the box
            PathArc { x: litOutline.nL + litOutline.d; y: litOutline.py - litOutline.fb; radiusX: litOutline.fb + litOutline.d; radiusY: litOutline.fb + litOutline.d; direction: PathArc.Counterclockwise }
            PathLine { x: litOutline.nL + litOutline.d; y: litOutline.bh + litOutline.ft }
            PathCubic {   // out of the neck into the box (a quarter circle, or the S up the box's side)
                control1X: litOutline.nL + litOutline.d
                control1Y: litOutline.bh + litOutline.ft - (litOutline.sL ? 0.6 * litOutline.sH : litOutline.k)
                control2X: litOutline.sL ? litOutline.bx + litOutline.d : litOutline.nL - litOutline.ft + litOutline.k
                control2Y: litOutline.sL ? litOutline.bh - litOutline.br + 0.6 * litOutline.sH : litOutline.bh - litOutline.d
                x: litOutline.sL ? litOutline.bx + litOutline.d : litOutline.nL - litOutline.ft
                y: litOutline.sL ? litOutline.bh - litOutline.br : litOutline.bh - litOutline.d
            }
            // the box: bottom left of the neck, left side, back to the start
            PathLine { x: litOutline.sL ? litOutline.bx + litOutline.d : litOutline.bx + litOutline.br
                       y: litOutline.sL ? litOutline.bh - litOutline.br : litOutline.bh - litOutline.d }
            PathArc { x: litOutline.bx + litOutline.d; y: litOutline.bh - litOutline.br; radiusX: litOutline.br - litOutline.d; radiusY: litOutline.br - litOutline.d }
            PathLine { x: litOutline.bx + litOutline.d; y: litOutline.br }
            PathArc { x: litOutline.bx + litOutline.br; y: litOutline.d; radiusX: litOutline.br - litOutline.d; radiusY: litOutline.br - litOutline.d }
        }
    }

    // …a panel of its own (not joined: "screen", ⚙'s All settings): the box and the panel each outlined
    // apart (one path would draw a neck to a panel that has none, ending on its corner)
    Rectangle {     // (written out twice, not an inline component: a new one isn't found by a reload in place)
        visible: box.lit && box.panelShown && !bc.joined
        opacity: bc.panel.opacity
        z: 50
        x: mc.card.x + 1; y: 1; width: mc.card.width - 2; height: Theme.pillHeight - 2
        radius: Math.max(1, mc.card.radius - 1)
        color: "transparent"
        border.width: 2; border.color: Theme.accent
    }
    Rectangle {
        visible: box.lit && box.panelShown && !bc.joined
        opacity: bc.panel.opacity
        z: 50
        x: bc.panel.x + 1; y: bc.panel.y + 1; width: bc.panel.width - 2; height: bc.panel.height - 2
        radius: Math.max(1, bc.panel.radius - 1)
        color: "transparent"
        border.width: 2; border.color: Theme.accent
    }

    // popups under the tabs (outside the card, which clips); sized to what's in it for the input mask
    // (in the popup window: at the same place on the screen, the right way up there already)
    Item {
        id: popupLayer
        z: 5
        parent: box.popupsOut ? box.popupWindow.contentItem : box
        x: box.turned ? (box.popupsOut ? box.popupOutRect.x : box.popupAlong) : box.popupsOut ? box.windowX : 0
        y: box.turned ? (box.popupsOut ? box.popupOutRect.y : box.popupTop)
           : !box.popupsOut ? box.popupTop
           : box.flipped ? box.popupWindow.height - box.windowY - box.popupTop - height : box.windowY + box.popupTop
        transform: [
            Scale { origin.y: popupLayer.height / 2; yScale: box.flipped && !box.popupsOut ? -1 : 1 },
            Matrix4x4 { matrix: box.turned && !box.popupsOut ? box.uprightMatrix(popupLayer.width) : Qt.matrix4x4() }
        ]
        width: childrenRect.x + childrenRect.width
        height: childrenRect.y + childrenRect.height
    }
}
