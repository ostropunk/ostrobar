import QtQuick
import QtQml
import Quickshell
import Quickshell.Wayland
import qs.elements

PanelWindow {
    id: win
    required property var modelData         // "<monitor> <edge>" (shell.qml)
    readonly property string edge: String(modelData).split(" ").pop()
    screen: Quickshell.screens.find(s => s.name === String(modelData).split(" ").slice(0, -1).join(" ")) ?? null
    // every bar is laid out and drawn as the top one (in `stage`): along it x, away from the edge y.
    // On the bottom edge that's flipped upside down as a whole; on a side ("side": "left"/"right" in
    // config.json) turned onto its side: x↔y, the right one mirrored too. What has to read the right
    // way (the pills, a card's content) is turned back where it's drawn (PillBox `flipped`, `turned`)
    readonly property bool flipped: edge === "bottom"
    readonly property bool vertical: edge === "left" || edge === "right"
    readonly property bool wide: vertical && Config.sideWidth(screen?.name ?? "", edge) === "wide"
    // the bar's own lengths: along it, across it (the window's), and its strip (reserved on the screen)
    readonly property real along: vertical ? height : width
    readonly property real across: vertical ? width : height
    // a side bar's thickness, from the bar's font: compact, a glyph or two characters a row; wide, a
    // glyph and two, or four; with a tab's insets and the bar's own margin (never thinner than a top bar)
    FontMetrics { id: barFont; font.family: Theme.font; font.pixelSize: Theme.fontSize }
    readonly property real rowNeed: wide ? Math.max(barFont.advanceWidth("0000"), Theme.iconSize + Theme.space(1) + barFont.advanceWidth("00"))
                                         : Math.max(barFont.advanceWidth("00"), Theme.iconSize)
    // a pill across the bar (its tab's thickness): a top bar's pill height, or the side bar's less its margin
    readonly property int pillThick: barThick - (Theme.barHeight - Theme.pillHeight)
    // a side bar's characters a row (Glyph, TabRow: the pills' text stands upright in rows); 0 elsewhere
    readonly property int sideChars: !vertical ? 0 : wide ? 4 : 2
    readonly property int barThick: !vertical ? Theme.barHeight
        : Math.max(Theme.barHeight, Math.ceil(rowNeed + 2 * Theme.tabInset + Theme.barHeight - Theme.pillHeight))

    anchors { top: edge !== "bottom"; bottom: edge !== "top"; left: edge !== "right"; right: edge !== "left" }
    // room for the tallest card (sound with many devices/apps), or as far as a PillBox's card or
    // panel reaches (the mail client full screen); only the bar strip is reserved, and the mask lets
    // clicks fall through everywhere else. The room is there only while something may open: the
    // pointer on a pill that opens a card, a card or panel open, the second row (⋯), the keyboard on
    // the bar. Otherwise the window is the strip alone (and what popups or a closing card still reach):
    // a window as tall as a card took ~7-8 MB more per bar on each monitor, all the time.
    readonly property bool roomWanted: navActive || moreOpen
        || boxes.some(g => g.open || g.cardHovered || g.boxPills.some(p => p.tabHovered === true || p.folded === true))
    // grown at once (before a card's first frame), shrunk a moment after everything closed (its
    // closing animation, a pointer passing from one pill to the next)
    property bool roomHeld: false
    onRoomWantedChanged: { if (roomWanted) { roomHeld = true; shrinkLater.stop() } else shrinkLater.restart() }
    Timer { id: shrinkLater; interval: 1200; onTriggered: win.roomHeld = win.roomWanted }
    readonly property real reachNeeded: Math.max(roomHeld ? barThick + 900 : barThick,
                                                 ...boxes.map(g => Math.ceil(g.windowY + g.reach) + 10))
    implicitHeight: vertical ? 0 : Math.min(screen?.height ?? 1440, reachNeeded)
    implicitWidth: vertical ? Math.min(screen?.width ?? 2560, reachNeeded) : 0
    exclusionMode: ExclusionMode.Normal
    exclusiveZone: barThick
    color: "transparent"

    WlrLayershell.namespace: "ostrobar"
    // a mode's bar over fullscreen windows too (config.json "modes": "overlay": true)
    WlrLayershell.layer: Modes.overlay ? WlrLayer.Overlay : WlrLayer.Top
    // (while the keyboard drives the bar, the bar has it already: no pill goes exclusive then, which
    // would clear the navigation's click-outside grab and end it, e.g. the launcher's search peek)
    WlrLayershell.keyboardFocus: keyboard.navClaiming || (!navActive && boxes.some(g => g.wantsExclusive)) ? WlrKeyboardFocus.Exclusive
                               : navActive || boxes.some(g => g.wantsKeyboard) ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None

    // ───────── PillBoxes (elements/PillBox.qml): they register here, and the bar keeps one card open ─────────
    property var boxes: []
    function registerBox(g) { if (!boxes.includes(g)) boxes = boxes.concat([g]) }
    function unregisterBox(g) { boxes = boxes.filter(o => o !== g) }
    function blocksHover(g) { return boxes.some(o => o !== g && o.pinned) }
    // (cards kept open beside each other, elements/CardGrab.qml, stay)
    function boxOpened(g) { for (const o of boxes) if (o !== g && !o.pinnedPill?.keptBeside?.()) o.closeAll() }
    readonly property bool anyCardOpen: boxes.some(g => g.open)
    // An open card, peek or panel is what you look at: always over every other pill. A box lifts
    // itself over its own row (PillBox z); this lifts its row (left / centre / right) over the others,
    // which otherwise stack in the order they're declared (the right row over the centre).
    // ───────── the second row: boxes moved there for lack of room (giveWay "hide"), opened by ⋯ ─────────
    // It comes up under the bar, over the windows (no room reserved), each box in its own section.
    property var moreBoxes: []              // the moved boxes, in the rows' order (set by GiveWay)
    property string moreSide: "left"        // where ⋯ shows: the row of the first box that moved
    readonly property string moreNames: moreBoxes.map(b => b.boxPills.map(p => Accessibility.clean(p.accessibleName || p.objectName)).filter(s => s).join(", ")).join(", ")
    property bool morePinned: false         // clicked open
    property bool moreHeld: false           // hovered open (⋯ or the row), until a moment after leaving
    property bool moreButtonHovered: false
    // (open while the keyboard drives the bar too: its pills come after the bar's, Super+B reaches them)
    readonly property bool moreOpen: moreBoxes.length > 0 && (morePinned || moreHeld || navActive)
    readonly property bool moreInside: moreButtonHovered || moreBoxes.some(b => b.cardHovered || b.open)
    onMoreInsideChanged: { if (moreInside) { moreHeld = true; moreLeave.stop() } else moreLeave.restart() }
    Timer { id: moreLeave; interval: 400; onTriggered: win.moreHeld = false }
    onMoreBoxesChanged: if (!moreBoxes.length) morePinned = false
    function toggleMorePinned() { morePinned = !morePinned; if (!morePinned && !moreInside) moreHeld = false }
    // a moved pill opened by a keybind or IPC (CardPill.pin / togglePin): the row opens, then the pill
    function openMoreFor(p, then) { morePinned = true; Qt.callLater(then) }
    // which of the three sections holds an item (a box, a pill): "start", "middle" or "end" (on a side
    // bar its top, middle and bottom); "" for the second row's boxes
    function sectionOf(item) {
        for (let p = item; p; p = p.parent) {
            if (p === leftSection) return "start";
            if (p === centerSection) return "middle";
            if (p === rightSection) return "end";
        }
        return "";
    }
    function holdsOpen(section) {
        return boxes.some(g => {
            if (!g.open) return false;
            for (let p = g; p; p = p.parent) if (p === section) return true;
            return false;
        });
    }
    // each box's input areas: the card (with its pills), the bridge, the panel, the popups
    // a rectangle in the stage → in the window (the bottom bar's stage is upside down, a side bar's
    // on its side): for the input mask
    function mapRect(x, y, w, h) {
        const sx = x - (vertical ? stage.scrollX : 0);
        return edge === "bottom" ? Qt.rect(x, height - y - h, w, h)
             : edge === "left" ? Qt.rect(y, sx, h, w)
             : edge === "right" ? Qt.rect(width - y - h, sx, h, w)
             : Qt.rect(x, y, w, h);
    }
    Variants {
        id: boxRegions
        model: win.boxes
        delegate: Region {
            id: gr
            required property var modelData
            Region {
                readonly property rect r: win.mapRect(gr.modelData.windowX + gr.modelData.card.x, gr.modelData.windowY + gr.modelData.card.y,
                                                      gr.modelData.visible ? gr.modelData.card.width : 0, gr.modelData.card.height)
                x: r.x; y: r.y; width: r.width; height: r.height
            }
            Region {
                readonly property rect r: win.mapRect(gr.modelData.windowX + gr.modelData.bridge.x, gr.modelData.windowY + gr.modelData.bridge.y,
                                                      gr.modelData.bridge.visible ? gr.modelData.bridge.width : 0, gr.modelData.bridge.height)
                x: r.x; y: r.y; width: r.width; height: r.height
            }
            Region {
                readonly property rect r: win.mapRect(gr.modelData.windowX + gr.modelData.panel.x, gr.modelData.windowY + gr.modelData.panel.y,
                                                      gr.modelData.panel.visible ? gr.modelData.panel.width : 0, gr.modelData.panel.height)
                x: r.x; y: r.y; width: r.width; height: r.height
            }
            Region {
                readonly property rect r: win.mapRect(gr.modelData.windowX + gr.modelData.popups.x, gr.modelData.windowY + gr.modelData.popups.y,
                                                      // (a side bar's popups stand upright: on its side in the stage)
                                                      gr.modelData.popupsOut ? 0 : win.vertical ? gr.modelData.popups.height : gr.modelData.popups.width,
                                                      win.vertical ? gr.modelData.popups.width : gr.modelData.popups.height)
                x: r.x; y: r.y; width: r.width; height: r.height
            }
            Region {    // a pill folded out beside a side bar
                readonly property rect r: win.mapRect(gr.modelData.windowX + gr.modelData.foldRect.x, gr.modelData.windowY + gr.modelData.foldRect.y,
                                                      gr.modelData.foldRect.width, gr.modelData.foldRect.height)
                x: r.x; y: r.y; width: r.width; height: r.height
            }
        }
    }

    mask: Region { regions: boxRegions.instances.concat([stripRegion]) }   // every box's areas (above)

    // ───────── the popups' own window: only while captures treat the bar and the notifications
    // differently (Captures.qml), so one can be left out of them and the other not; the boxes move
    // their popups (the bell's) into it, at the same place on the screen ─────────
    readonly property var popupWindow: popupLoader.item
    readonly property var windows: popupWindow ? [win, popupWindow] : [win]     // for focus grabs
    LazyLoader {
        id: popupLoader
        active: Captures.splitPopups
        PanelWindow {
            id: pw
            screen: win.screen
            // on the bar's edge: a top or bottom bar's as wide as the screen, as far down as the lowest
            // popup reaches; a side bar's as the bar's own window (the popups placed as there: PillBox)
            anchors { top: win.edge !== "bottom"; bottom: win.edge !== "top"; left: win.edge !== "right"; right: win.edge !== "left" }
            implicitHeight: win.vertical ? 0 : Math.max(win.barThick, ...win.boxes.map(g => Math.ceil(g.windowY + g.popupTop + g.popups.height) + Theme.px(10)))
            implicitWidth: win.vertical ? win.width : 0
            exclusionMode: ExclusionMode.Ignore     // from the screen's edge, as the bar's window
            color: "transparent"
            WlrLayershell.namespace: "ostrobar-popups"
            WlrLayershell.layer: Modes.overlay ? WlrLayer.Overlay : WlrLayer.Top
            // a reply typed into a popup
            WlrLayershell.keyboardFocus: win.boxes.some(g => g.popupClaim) ? WlrKeyboardFocus.Exclusive
                                       : win.boxes.some(g => g.popupWantsKeyboard) ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
            mask: Region { regions: popupRegions.instances }
            Variants {
                id: popupRegions
                model: win.boxes
                delegate: Region {
                    required property var modelData
                    x: modelData.popups.x; y: modelData.popups.y
                    width: modelData.popups.width; height: modelData.popups.height
                }
            }
        }
    }
    // while the bar scrolls: the whole strip, so the wheel over a gap reaches it
    property Region stripRegion: Region {
        readonly property rect r: win.mapRect(stage.scrollX, 0, stage.scrolling ? win.along : 0, win.barThick)
        x: r.x; y: r.y; width: r.width; height: r.height
    }


    // ───────── the boxes: from config.json (ConfigBox builds each one with its pills) ─────────
    // this monitor's rows: "bar", or its own layout under "monitors"
    readonly property var layout: Config.layoutFor(screen?.name ?? "", edge)
    // the rows, laid out as for the top edge; on the bottom one turned upside down as a whole
    Item {
        id: stage
        width: layoutWidth; height: win.across
        x: win.vertical ? 0 : -scrollX      // (scrolling: the rows slide; x, not a transform, so input follows)
        Keys.onPressed: e => keyboard.tabFromField(e)
        // top: as it is; bottom: upside down; a side: on its side (x↔y; the right one mirrored), its
        // scrolling (along the bar) inside the turn
        transform: Matrix4x4 {
            matrix: win.edge === "bottom" ? Qt.matrix4x4(1, 0, 0, 0,  0, -1, 0, stage.height,  0, 0, 1, 0,  0, 0, 0, 1)
                  : win.edge === "left" ? Qt.matrix4x4(0, 1, 0, 0,  1, 0, 0, -stage.scrollX,  0, 0, 1, 0,  0, 0, 0, 1)
                  : win.edge === "right" ? Qt.matrix4x4(0, -1, 0, win.width,  1, 0, 0, -stage.scrollX,  0, 0, 1, 0,  0, 0, 0, 1)
                  : Qt.matrix4x4()
        }
    // ───────── the last resort of all: the bar scrolls sideways ─────────
    // Once every step is taken and the rows are still wider than the screen (a phone-sized one, a big
    // scale), the rows are laid out as wide as they need and slide: the wheel over a gap, Shift+wheel
    // anywhere (a pill's own wheel lets Shift go: WheelArea), a touchpad's sideways swipe; the keyboard
    // navigation keeps its pill in view. ‹ › at the edges say there's more. config.json "overflow":
    // "scroll" scrolls instead of using the second row at all.
    readonly property bool scrollFirst: (Config.data.overflow ?? "row") === "scroll"
    readonly property bool scrolling: fit.scrolling
    readonly property real layoutWidth: scrolling ? Math.max(win.along, need) : win.along
    property real scrollX: 0
    readonly property real scrollMax: Math.max(0, layoutWidth - win.along)
    onScrollMaxChanged: scrollBy(0)
    function scrollBy(d) { scrollX = Math.max(0, Math.min(scrollMax, scrollX + d)) }
    // a pill in view, with a little room beside it
    function scrollToShow(item) {
        if (!scrolling || !item) return;
        const x = item.mapToItem(stage, 0, 0).x, m = Theme.px(40);
        if (x - scrollX < m) scrollBy(x - scrollX - m);
        else if (x + item.width - scrollX > win.along - m) scrollBy(x + item.width - scrollX - (win.along - m));
    }
    MouseArea {     // under the rows: the wheel over a gap, or one a pill let go
        x: stage.scrollX; width: win.along; height: win.barThick
        enabled: stage.scrolling
        acceptedButtons: Qt.NoButton
        onWheel: e => {
            const d = e.angleDelta.x !== 0 ? e.angleDelta.x : e.angleDelta.y !== 0 ? e.angleDelta.y : e.pixelDelta.x * 4;
            stage.scrollBy(-d / 120 * Theme.px(60));
        }
    }
    // left: a row from the left edge; cards grow rightwards
    Row {
        id: leftSection
        x: Theme.px(10); y: Theme.px(5)
        z: win.holdsOpen(leftSection) ? 10 : 0
        spacing: Theme.boxGap
        Repeater {
            id: leftRep
            model: leftBoxes.list
            delegate: ConfigBox { required property string spelled; window: win; spec: JSON.parse(spelled); grow: spec.grow ?? "right" }
        }
        ConfigBox {   // ⋯: opens the second row, at this row's inner end
            id: leftMoreBox
            window: win; grow: "right"; spec: ({ name: "more", pills: [] })
            readonly property bool overflow: true
            MorePill { side: "left" }
        }
    }

    // how wide a row is in the bar: its visible boxes as pills (an open card doesn't count), with gaps
    function rowSpan(section) {
        let w = 0, n = 0;
        for (const k of section.children) if (k.tabsWidth !== undefined && k.visible) { w += k.tabsWidth; n++ }
        return w + Math.max(0, n - 1) * Theme.boxGap;
    }
    readonly property real leftEnd: leftSection.x + rowSpan(leftSection)              // where the left row ends
    readonly property real rightStart: layoutWidth - Theme.space(2) - rowSpan(rightSection)   // and the right one starts (its margin, as rightSection's)

    // how wide the rows want to be (GiveWay: what to do when it's more than there is)
    readonly property real need: Theme.px(10) + Theme.space(2) + rowSpan(leftSection) + rowSpan(centerSection) + rowSpan(rightSection) + 2 * Theme.boxGap
    // the rows' boxes: after a change of the config only the changed ones are made anew
    RowBoxes { id: leftBoxes; specs: win.layout.left }
    RowBoxes { id: centerBoxes; specs: win.layout.center; onChanged: centerRep.refresh() }
    RowBoxes { id: rightBoxes; specs: win.layout.right }
    GiveWay {
        id: fit
        win: win; stage: stage
        leftSection: leftSection; centerSection: centerSection; rightSection: rightSection
        leftRep: leftRep; centerRep: centerRep; rightRep: rightRep
        leftBoxes: leftBoxes; centerBoxes: centerBoxes; rightBoxes: rightBoxes
        leftMoreBox: leftMoreBox; rightMoreBox: rightMoreBox; moreLeft: moreLeft
        moreCenter: moreCenter; moreRight: moreRight; moreFlow: moreFlow
    }
    // centre: the anchor box centred (or its pill with "anchor": true): the one with "anchor": true, else the middle one (with an even
    // number, the gap between the two middle ones is), the others chained outwards from it; cards
    // grow away from it. When the left or the
    // right row reaches into it (a long title, a long departure), the whole centre moves aside to
    // keep one gap from them, and back to the middle once there's room; with no room either side,
    // it's centred in what's left.
    Item {
        id: centerSection
        width: stage.layoutWidth; y: Theme.px(5)
        z: win.holdsOpen(centerSection) ? 10 : 0
        readonly property int count: win.layout.center.length
        property var boxes: []           // the ConfigBoxes, in order
        readonly property int gap: Theme.boxGap
        // the box set "anchor": true (the first one), else -1
        readonly property int anchorAt: win.layout.center.findIndex(b => b.anchor)
        // (a box moved to the second row takes no room here)
        function w(p) { return p && p.visible && !p.moved ? p.width : 0 }
        function wc(p) { return p && p.visible && !p.moved ? p.tabsWidth : 0 }      // as pills (no open card)
        // how far the centre moves aside (0: it's in the middle)
        readonly property real shift: {
            const xs = [], n = count;
            for (let i = 0; i < n; i++) xs.push(place(i, wc));
            let lo = Infinity, hi = -Infinity;
            for (let i = 0; i < n; i++) if (wc(boxes[i])) { lo = Math.min(lo, xs[i]); hi = Math.max(hi, xs[i] + wc(boxes[i])) }
            if (lo === Infinity) return 0;
            const minX = stage.leftEnd + gap, maxX = stage.rightStart - gap;
            if (hi - lo > maxX - minX) return Math.round((minX + maxX) / 2 - (lo + hi) / 2);   // no room: centred in what's left
            if (lo < minX) return Math.ceil(minX - lo);
            if (hi > maxX) return Math.floor(maxX - hi);
            return 0;
        }
        function xOf(i) { return place(i, w) + shift }
        // where box i goes with the anchor (or middle) centred, the boxes this wide (w: as they are, wc: as pills)
        function place(i, w) {
            const n = count, W = stage.layoutWidth;
            const m = anchorAt >= 0 ? anchorAt : n % 2 ? (n - 1) / 2 : -1;
            if (m >= 0) {   // an anchor (or a middle) box: centred, the rest chained off its edges
                // (its anchored pill's middle, if it has one, else its own, on the screen's middle)
                const b = boxes[m], mid = w(b) && b.anchorMid >= 0 ? b.anchorMid : w(b) / 2;
                const xs = []; xs[m] = Math.round(W / 2 - mid);
                for (let k = m - 1; k >= 0; k--) xs[k] = xs[k + 1] - (w(boxes[k]) ? gap : 0) - w(boxes[k]);
                for (let k = m + 1; k < n; k++) xs[k] = xs[k - 1] + w(boxes[k - 1]) + (w(boxes[k - 1]) ? gap : 0);
                return xs[i] ?? 0;
            }
            const c = Math.round(W / 2), h = n / 2, xs = [];
            for (let k = h - 1; k >= 0; k--) xs[k] = (k === h - 1 ? c - gap / 2 : xs[k + 1] - (w(boxes[k]) ? gap : 0)) - w(boxes[k]);
            for (let k = h; k < n; k++) xs[k] = k === h ? c + gap / 2 : xs[k - 1] + w(boxes[k - 1]) + (w(boxes[k - 1]) ? gap : 0);
            return xs[i] ?? 0;
        }
        function growOf(i) {
            const m = anchorAt >= 0 ? anchorAt : (count - 1) / 2;
            return i < m ? "left" : i > m ? "right" : "center";
        }
        Repeater {
            id: centerRep
            model: centerBoxes.list
            // the boxes as they are now, from the repeater itself: patched in place by index, a new
            // layout's removals came after its additions and left the old (gone) boxes in the list,
            // the new ones out (a lone "clock" in the centre drew nowhere)
            function refresh() { centerSection.boxes = Array.from({ length: count }, (_, k) => itemAt(k)) }
            onItemAdded: refresh()
            onItemRemoved: Qt.callLater(refresh)
            delegate: ConfigBox {
                required property string spelled
                required property int index
                window: win
                spec: JSON.parse(spelled)
                grow: spec.grow ?? centerSection.growOf(index)
                x: centerSection.xOf(index)
            }
        }
    }

    // right: a row against the right edge; cards grow leftwards
    Row {
        id: rightSection
        anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
        y: Theme.px(5)
        z: win.holdsOpen(rightSection) ? 10 : 0
        spacing: Theme.boxGap
        ConfigBox {   // ⋯: opens the second row, at this row's inner end
            id: rightMoreBox
            window: win; grow: "left"; spec: ({ name: "more", pills: [] })
            readonly property bool overflow: true
            MorePill { side: "right" }
        }
        Repeater {
            id: rightRep
            model: rightBoxes.list
            delegate: ConfigBox { required property string spelled; window: win; spec: JSON.parse(spelled); grow: spec.grow ?? "left" }
        }
    }

    // the second row (see moreBoxes): under the bar, its boxes in the same three sections. A box
    // moves here whole (its pills stay together, as you grouped them) and back once there's room
    // ‹ › at the window's edges while the bar scrolls: more that way (a click scrolls a page)
    Repeater {
        model: stage.scrolling ? [-1, 1] : []
        delegate: Rectangle {
            required property int modelData
            visible: modelData < 0 ? stage.scrollX > 0 : stage.scrollX < stage.scrollMax
            x: stage.scrollX + (modelData < 0 ? 0 : win.along - width)
            y: Theme.px(5); z: 20
            width: Theme.px(18); height: Theme.pillHeight
            radius: Theme.radius
            color: Theme.see(Theme.bgSolid)
            Glyph {
                anchors.centerIn: parent
                text: parent.modelData < 0 ? "‹" : "›"
                color: Theme.textSoft
                transform: Scale { origin.y: Theme.pillHeight / 2; yScale: win.flipped ? -1 : 1 }
            }
        }
    }
    Item {
        id: moreRow
        x: stage.scrollX    // (it doesn't scroll with the bar)
        width: win.along
        y: win.barThick + Theme.px(2)
        z: 5
        visible: win.moreOpen
        Row { id: moreLeft; x: Theme.px(10); spacing: Theme.boxGap }
        Row { id: moreCenter; anchors.horizontalCenter: parent.horizontalCenter; spacing: Theme.boxGap }
        Row { id: moreRight; anchors.right: parent.right; anchors.rightMargin: Theme.space(2); spacing: Theme.boxGap }
        // too many for that (a very narrow screen): all of them in the bar's order, in as many lines as it takes
        Flow { id: moreFlow; x: Theme.px(10); width: parent.width - Theme.px(20); spacing: Theme.boxGap }
    }
    }

    // ───────── the keyboard on the bar (Super+B): elements/BarNav.qml. What the pills and boxes read of it ─────────
    BarNav { id: keyboard; win: win; stage: stage; onNavHandOver: dir => win.navHandOver(dir) }
    signal navHandOver(int dir)         // F6: the keyboard on to the next bar (shell.qml)
    readonly property alias nav: keyboard
    readonly property alias navActive: keyboard.navActive
    readonly property alias navPill: keyboard.navPill
    readonly property alias navLevel: keyboard.navLevel
    readonly property alias navItem: keyboard.navItem
    readonly property alias navQuiet: keyboard.navQuiet
    function navFromMouse(key) { keyboard.navFromMouse(key) }
}
