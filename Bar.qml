import QtQuick
import QtQml
import Quickshell
import Quickshell.Wayland
import Quickshell.Hyprland
import qs.elements
import "elements/CardNavigation.js" as CardNavigation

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
    WlrLayershell.keyboardFocus: navClaiming || (!navActive && boxes.some(g => g.wantsExclusive)) ? WlrKeyboardFocus.Exclusive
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
    property var moreBoxes: []              // the moved boxes, in the rows' order (set by applyGiveWay)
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
        // Tab in a field being typed in that the field doesn't use itself (mail's fields, the
        // launcher's do): on to the next one in the card's order, not Qt's own (which doesn't follow
        // the screen: the calendar's title went to "Today")
        Keys.onPressed: e => {
            if (!win.navActive || win.navLevel !== "typing" || (e.key !== Qt.Key_Tab && e.key !== Qt.Key_Backtab)) return;
            win.navLevel = "card";
            navKeys.forceActiveFocus();
            win.navStep(e.key === Qt.Key_Tab && !(e.modifiers & Qt.ShiftModifier) ? 1 : -1);
            e.accepted = true;
        }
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
    property bool scrolling: false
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

    // ───────── a screen too narrow for the rows: config.json's "giveWay", one step at a time ─────────
    // First the optional pills give way (cava: `optional`, a setting): `yielded`, they shrink away and
    // rest. Then config.json's steps: "shrink <pill>" (its short form: `compact`) or "hide <name>": a
    // box's name ("lockKeys") or a pill's type ("phone"), and either way the whole box moves to the
    // second row (a box is a group you made: it stays together). While the rows (as pills, an open card
    // doesn't count) are wider than the bar, the next step is taken; a step comes back once the bar has
    // the room it saved (an optional pill: all of its width), plus a little, so nothing flickers.
    readonly property real need: Theme.px(10) + Theme.space(2) + rowSpan(leftSection) + rowSpan(centerSection) + rowSpan(rightSection) + 2 * Theme.boxGap
    // the rows' boxes: after a change of the config only the changed ones are made anew
    RowBoxes { id: leftBoxes; specs: win.layout.left }
    RowBoxes { id: centerBoxes; specs: win.layout.center; onChanged: centerRep.refresh() }
    RowBoxes { id: rightBoxes; specs: win.layout.right }
    // the boxes from config.json with the section they belong in, in the rows' order (wherever they are now)
    function homeBoxes() {
        const out = [];
        for (const [rep, home] of [[leftRep, leftSection], [centerRep, centerSection], [rightRep, rightSection]])
            for (let i = 0; i < rep.count; i++) { const b = rep.itemAt(i); if (b) out.push({ box: b, home }) }
        return out;
    }
    readonly property var giveWay: {
        leftRep.count; centerRep.count; rightRep.count;
        leftBoxes.changes; centerBoxes.changes; rightBoxes.changes;     // (a box only moved)
        const all = homeBoxes().map(h => h.box);
        const out = [];
        for (const b of all) for (const p of b.boxPills) if (p.optional) out.push({ yieldPill: p });
        // (a mode's bar has its own steps, none unless it says: "modes": { "game": { "giveWay": [ … ] } })
        const steps = Modes.bar ? (Array.isArray(Modes.mode.giveWay) ? Modes.mode.giveWay : []) : (Config.data.giveWay ?? []);
        for (const step of steps) {
            const m = /^(shrink|hide)\s+(\S+)$/.exec(String(step).trim());
            if (!m) { console.warn(`config.json "giveWay": "${step}" isn't "shrink <pill>" or "hide <name>"`); continue }
            if (m[1] === "shrink") {
                const pills = [].concat(...all.map(b => b.name === m[2] ? b.boxPills : b.boxPills.filter(p => p.objectName === m[2])));
                if (pills.length) out.push({ shrink: pills });
                continue;
            }
            let boxes = all.filter(b => b.name === m[2] || b.boxPills.some(p => p.objectName === m[2]));
            // a box with a pill that shows popups under its tab (the notifications) stays: they'd go with it
            const stay = boxes.filter(b => b.boxPills.some(p => p.popup));
            if (stay.length) console.warn(`config.json "giveWay": "${step}": ${stay.map(b => b.name).join(", ")} stays (a pill in it shows popups under it)`);
            boxes = boxes.filter(b => !stay.includes(b));
            if (boxes.length && !scrollFirst) out.push({ move: boxes });
        }
        if (scrollFirst) return out;        // ("overflow": "scroll": no second row, it scrolls instead)
        // the last resort, once those run out and it still doesn't fit: more boxes move, one at a time,
        // from the rows' inner ends outwards (the right row and the left in turn), then the centre's
        // from its ends inwards. A row's outermost box stays (the workspaces, ⏻: something to hold on
        // to), and so does one with popups under it. The log says which, to put in giveWay yourself.
        const named = new Set([].concat(...out.filter(st => st.move).map(st => st.move)));
        const can = b => b && !named.has(b) && !b.boxPills.some(p => p.popup);
        const reps = rep => { const l = []; for (let i = 0; i < rep.count; i++) l.push(rep.itemAt(i)); return l };
        const left = reps(leftRep).slice(1).reverse(), right = reps(rightRep).slice(0, -1), centre = reps(centerRep);
        const auto = [];
        for (let i = 0; i < Math.max(left.length, right.length); i++) auto.push(right[i], left[i]);
        for (let a = 0, z = centre.length - 1; a <= z; a++, z--) { auto.push(centre[a]); if (z !== a) auto.push(centre[z]) }
        for (const b of auto) if (can(b)) out.push({ move: [b], auto: true });
        return out;
    }
    property int taken: 0                   // how many steps are taken now
    property var saved: []                  // the room each one saved (px)
    property real needBefore: 0             // the need before the last step, until its saving is known
    property string lastAutos: ""           // (the last-resort moves the log last told about)
    function applyGiveWay() {
        const homes = homeBoxes();
        for (const h of homes) { h.box.moved = false; for (const p of h.box.boxPills) { p.compact = false; p.yielded = false } }
        let firstSide = "";
        for (let i = 0; i < taken; i++) {
            const st = giveWay[i];
            if (st.shrink) for (const p of st.shrink) p.compact = true;
            if (st.move) for (const b of st.move) {
                b.moved = true;
                // (⋯ goes where the first box that shows anything went: an empty window title doesn't count)
                if (!firstSide && b.boxPills.some(p => p.shown))
                    firstSide = homes.find(h => h.box === b)?.home === leftSection ? "left" : "right";
            }
        }
        // an optional pill in a moved box isn't held back: the second row has the room
        for (let i = 0; i < taken; i++) { const p = giveWay[i].yieldPill; if (p) p.yielded = !p.box?.moved }
        moreSections = new Set(homes.filter(h => h.box.moved).map(h => h.home)).size;
        placeBoxes(homes);
        win.moreBoxes = homes.filter(h => h.box.moved).map(h => h.box);
        if (firstSide) win.moreSide = firstSide;
        autoLog.restart();
    }
    // the last-resort moves, said once the bar has settled (not at every step on the way)
    Timer {
        id: autoLog
        interval: 3000
        onTriggered: {
            const autos = stage.giveWay.slice(0, stage.taken).filter(st => st.auto).map(st => `"hide ${st.move[0].name}"`);
            if (autos.join() === stage.lastAutos) return;
            stage.lastAutos = autos.join();
            if (autos.length) console.info(`config.json "giveWay" ran out of steps here: the bar also moved ${autos.join(", ")} (add them to choose the order)`);
        }
    }
    // the second row's boxes fit side by side in their three sections (else they wrap: moreFlow)
    property int moreSections: 0            // how many of the three sections the moved boxes come from
    readonly property bool moreFits: {
        const w = win.moreBoxes.reduce((s, b) => s + b.tabsWidth, 0) + Math.max(0, win.moreBoxes.length - 1) * Theme.boxGap;
        return w + Math.max(0, moreSections - 1) * 2 * Theme.boxGap <= win.along - Theme.px(20);
    }
    // (after this change has gone round, not inside it: placing boxes changes what it reads. Named
    // through `stage`: a child object, the Timer doesn't see its parent's functions by their names
    // alone, and Qt.callLater's arrow, run later, didn't either: "homeBoxes is not defined")
    onMoreFitsChanged: placeLater.restart()
    Timer { id: placeLater; interval: 0; onTriggered: stage.placeBoxes(stage.homeBoxes()) }
    // boxes that just moved are shown again once frames without them are drawn (placeBoxes): two, the
    // first can have been on its way already. A bar nobody sees draws none: they wait till it's seen
    property var justMoved: []
    property bool centreStale: false        // … and the centre's boxes made anew then
    property int framesLeft: 0
    function showMoved() { framesLeft = 2; stage.Window.window?.update() }
    Connections {
        target: stage.framesLeft > 0 ? stage.Window.window : null
        function onFrameSwapped() {
            if (--stage.framesLeft > 0) { stage.Window.window.update(); return }
            const boxes = stage.justMoved, centre = stage.centreStale;
            stage.justMoved = []; stage.centreStale = false;
            for (const b of boxes) if (b) b.parked = Qt.binding(() => b.moved && !win.moreOpen);
            if (centre) { centerRep.model = []; centerRep.model = centerBoxes.list }
        }
    }
    // each box where it belongs now: its own section, or the second row's one; in the rows' order
    function placeBoxes(homes) {
        const moreOf = h => !moreFits ? moreFlow : h.home === leftSection ? moreLeft : h.home === centerSection ? moreCenter : moreRight;
        for (const h of homes) {
            const b = h.box, want = b.moved ? moreOf(h) : h.home;
            if (b.parent !== want) {
                // hidden while it moves, shown again in its new place: a box made visible in one parent
                // and moved to another in the same frame wasn't drawn there (back from the second row:
                // a gap in the bar until a restart)
                b.parked = true;
                b.parent = want;
                // (the second row can be a Flow, which sets y as it wraps; the bar's rows set only x)
                if (!b.moved) b.y = 0;
                // (a centre box is placed by its own x; a Row set it while it was in the second row)
                if (want === centerSection) b.x = Qt.binding(() => centerSection.xOf(b.index));
                // a centre box back from the second row was laid out and visible but never drawn again
                // (only through a layer: a stale scene node; nothing else brought it back): the centre's
                // boxes are made anew instead. (Only when the bar gets room back: an open centre card closes.)
                if (want === centerSection) centreStale = true;
                justMoved.push(b); showMoved();
                continue;
            }
            b.parked = Qt.binding(() => b.moved && !win.moreOpen);
        }
        // Rows lay out in their children's order: back in the configured one (⋯ at the inner ends)
        // (an item put back goes last: when the order is off, each goes out and back in turn)
        const order = (row, list, before, after) => {
            const want = [before, ...list.filter(b => b.parent === row), after].filter(b => b);
            const now = [...row.children].filter(k => want.includes(k));
            if (now.every((k, i) => k === want[i])) return;
            for (const b of want) { b.parent = reorderHold; b.parent = row }
        };
        const boxesOf = home => homes.filter(h => h.home === home).map(h => h.box);
        order(leftSection, boxesOf(leftSection), null, leftMoreBox);
        order(rightSection, boxesOf(rightSection), rightMoreBox, null);
        order(moreLeft, boxesOf(leftSection), null, null);
        order(moreCenter, boxesOf(centerSection), null, null);
        order(moreRight, boxesOf(rightSection), null, null);
        order(moreFlow, homes.map(h => h.box), null, null);
    }
    // new steps (the rows changed, a mode's bar, another "giveWay"): the ones taken stay taken only as far
    // as the new list begins with the same steps; past that the old count would move other boxes
    // (a smaller bar then took its first last-resort moves at once, and the boxes it moved back from the
    // second row's window weren't drawn again)
    property var stepKeys: []
    function stepKey(st) {
        return st.yieldPill ? "y:" + st.yieldPill.objectName : st.shrink ? "s:" + st.shrink.map(p => p.objectName).join(",")
            : "m:" + st.move.map(b => b.name).join(",");
    }
    onGiveWayChanged: {
        const keys = giveWay.map(stepKey);
        let same = 0;
        while (same < Math.min(keys.length, stepKeys.length) && keys[same] === stepKeys[same]) same++;
        stepKeys = keys;
        taken = Math.min(taken, same); saved = saved.slice(0, taken); flapped = ({}); applyGiveWay();
    }
    // an optional pill coming up (cava, as music starts) where the bar has no room for it: it stays
    // away instead of showing for a moment and pushing a box into the second row
    Instantiator {
        model: stage.giveWay.filter(st => st.yieldPill).map(st => st.yieldPill)
        delegate: Connections {
            required property var modelData
            target: modelData
            function onShownChanged() { stage.optionalShown(modelData) }
        }
    }
    function optionalShown(p) {
        if (!p.shown) return;
        const i = giveWay.findIndex(st => st.yieldPill === p);
        if (i < taken || i < 0) return;                  // (already held back)
        if (need - p.width + p.naturalWidth <= win.along) return;
        const s = saved.slice();
        for (let k = taken; k <= i; k++) s[k] = giveWay[k].yieldPill?.naturalWidth ?? 0;
        saved = s; taken = i + 1; needBefore = 0; applyGiveWay(); settle(400);
    }
    // the room step i would take back now: a moved box's width as it is (and its gap), an optional pill's
    // whole width; a shrink, what it saved when taken. (Not what a move saved when it was taken: pills
    // still loading are wide for a moment, the departures' "SL …", and a step taken then never fit back.)
    // A move that had to be taken again right after it came back (a box narrower in the second row than in
    // its own: the window title, 20 px there, 190 here) counts what it saved instead, else the bar would
    // move it back and forth for ever. Forgotten when the steps or the bar's width change.
    function giveBack(i) {
        const st = giveWay[i];
        if (!st) return 0;
        if (st.yieldPill) return st.yieldPill.naturalWidth ?? (saved[i] ?? 0);
        if (st.move) {
            const now = st.move.reduce((w, b) => w + (b.boxPills.some(p => p.shown) ? b.tabsWidth + Theme.boxGap : 0), 0);
            return flapped[i] ? Math.max(now, saved[i] ?? 0) : now;
        }
        return saved[i] ?? 0;
    }
    property var flapped: ({})              // step → true: it came back and had to go again at once
    property var backAt: ({})               // step → when it last came back (ms)
    // the rows' widths follow a step at the next frame (Row lays out then), and a pill shrinks away in
    // Theme.anim: after a step, wait for the need to change, then 120 ms to settle; else 400 ms
    function settle(ms) { fitTimer.interval = ms; fitTimer.restart() }
    onNeedChanged: settle(120)
    onWidthChanged: { flapped = ({}); settle(120) }      // (another width: every step on trial again)
    Timer {
        id: fitTimer
        interval: 120
        onTriggered: {
            if (stage.needBefore > 0) {             // what the last step saved (an optional pill: all its width)
                const s = stage.saved.slice(), st = stage.giveWay[stage.taken - 1];
                s[stage.taken - 1] = Math.max(0, stage.needBefore - stage.need, st?.yieldPill?.naturalWidth ?? 0); stage.saved = s;
                stage.needBefore = 0;
            }
            if (stage.need > win.along && stage.taken < stage.giveWay.length) {
                // (back less than 3 s ago: it flaps; from now on it comes back only for what it saves)
                if (Date.now() - (stage.backAt[stage.taken] ?? 0) < 3000)
                    stage.flapped = Object.assign({}, stage.flapped, { [stage.taken]: true });
                stage.needBefore = stage.need; stage.taken++; stage.applyGiveWay(); stage.settle(400);
            } else if (stage.taken > 0) {
                // back as many steps at once as the room they saved fits (a wider screen: all at once)
                let n = stage.taken, room = win.along - stage.need - 24;
                while (n > 0 && room >= stage.giveBack(n - 1)) { room -= stage.giveBack(n - 1); n-- }
                if (n < stage.taken) {
                    const at = Object.assign({}, stage.backAt);
                    for (let k = n; k < stage.taken; k++) at[k] = Date.now();
                    stage.backAt = at;
                    stage.taken = n; stage.saved = stage.saved.slice(0, n); stage.applyGiveWay(); stage.settle(400);
                }
            }
            // every step taken and still too wide: the bar scrolls
            stage.scrolling = stage.need > win.along && stage.taken >= stage.giveWay.length;
        }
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
    Item { id: reorderHold; visible: false }     // (placeBoxes: a box passes through here to go last)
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

    // ───────── keyboard navigation: Super+B (ipc call bar nav) on the focused monitor ─────────
    // (The keys named here are the arrows preset's: yours are in keys.json, elements/KeyMap.qml.)
    // On the bar: ←/→ (Tab / Shift+Tab; h / l with vim's keys) move between the pills with a card, left to right
    // over all rows. ↓ goes into its card (opening it first, unless it's peeking), Enter / Space
    // too, opened pinned; keys this doesn't use reach the card (r, F11 …). The arrows move between
    // the card's buttons, sliders and fields by direction (Tab / Shift+Tab in reading order),
    // ←/→ on a slider move it, Space or Enter use it and stay (an action that closes its card, an app
    // opening, ends the navigation so the app gets the keyboard); on a field, Space / Enter start typing
    // and Esc ends it. ↑ from the first one, or Esc, comes back to the bar; Esc there (or Super+B,
    // or a click outside) leaves. A ring shows the focused pill while its card is closed; an open
    // card or panel is outlined itself (PillBox.lit). config.json "keyboardPeek": true opens each
    // one's hover card while moving (on a side bar the pill folds out instead, and the arrow into the
    // screen opens its peek; the next one goes into it). While this is on, the pills' own click-outside grabs rest
    // (CardPill) and this one stands for them.
    property bool navActive: false
    property var navPill: null          // the focused pill
    property var navOpened: null        // the pill Enter / ↓ pinned
    property string navLevel: "bar"     // "bar", "card" (moving in its card), "typing" (in a field)
    property var navItem: null          // the focused element in the card
    // a keybind isn't a click, so the compositor wouldn't give the bar the keyboard: it takes it
    // exclusively for a moment, then holds it on demand. (Exclusive the whole time would clear
    // the click-outside grab below at once.)
    property bool navClaiming: false
    Timer { id: navClaim; interval: 250; onTriggered: win.navClaiming = false }
    readonly property bool navPeek: Config.keyboardPeek
    // the pills to step through: the ones with a card, and the buttons (a workspace, the music
    // client, a tray icon): Enter / Space click those, and the navigation ends (an app, a workspace)
    function isButtonPill(p) { return p.peek === undefined && p.clickable === true && typeof p.clicked === "function" && p.a11ySpeaks === true }
    function navList() {
        const list = [];
        const walk = it => {
            if (!it || it.visible === false || it.width <= 0) return;
            if (it.peek !== undefined) { if (it.hasPeek || it.hasFull || it.clickStop) list.push(it); return }
            if (isButtonPill(it)) { list.push(it); return }
            for (const c of it.children ?? []) walk(c);
        };
        for (const g of boxes) walk(g.pillRow);
        // the bar's row first, then the second one (open: its boxes are visible), each along the bar (left
        // to right; a side bar's top to bottom: in the stage, where along is x on every edge)
        const row = p => p.box?.moved ? 1 : 0;
        return list.sort((a, b) => row(a) - row(b) || a.mapToItem(stage, 0, 0).x - b.mapToItem(stage, 0, 0).x);
    }
    // a button pill: the navigation ends first and the click comes once the bar has let go of the
    // keyboard (its window no longer active), so a window it opens gets the keyboard (else Hyprland
    // hands it back to the window before)
    property var navPressing: null
    function navPress(p) {
        navPressing = p;
        stopNav();
        if (!navHasKeyboard) navPressNow();
        else navPressSafety.restart();
    }
    function navPressNow() {
        const p = navPressing;
        navPressing = null;
        navPressSafety.stop();
        if (p) p.clicked({ button: Qt.LeftButton, accepted: false, x: 0, y: 0, modifiers: 0 });
    }
    // (only a safety net: should the compositor never take the keyboard back, the click still comes)
    Timer { id: navPressSafety; interval: 1000; onTriggered: win.navPressNow() }
    function startNav() {
        Accessibility.checkReader();
        const list = navList();
        if (!list.length) return;
        // a card or panel pinned open (by a click, a keybind): the keyboard goes into it, as it's
        // what you're looking at; everything else closes
        const pinned = list.find(p => p.pinned === true && p.open) ?? null;
        for (const g of boxes) if (!pinned || g !== pinned.box) g.closeAll();
        navClaiming = true;
        navClaim.restart();
        navActive = true;
        navFocus(pinned ?? navStartPill(list));
        if (pinned) navEnterLater.restart();        // (once the keyboard has it: into the card)
    }
    // where it starts (config.json "keyboardStart"): where you left off, an end of the bar, its middle,
    // or a pill by name
    property var navLast: null
    function navStartPill(list) {
        const at = Config.keyboardStart;
        const mid = p => { const c = p.mapToItem(stage, p.width / 2, 0).x - stage.scrollX; return Math.abs(c - win.along / 2) };
        const centre = () => list.reduce((a, b) => mid(b) < mid(a) ? b : a);
        if (at === "left") return list[0];
        if (at === "right") return list[list.length - 1];
        if (at === "center" || at === "centre") return centre();
        if (at === "last") return list.includes(navLast) ? navLast : centre();
        return list.find(p => p.objectName === at) ?? centre();
    }
    function stopNav() {
        if (!navActive) return;
        if (navOpened && navOpened.pinned) navOpened.close();
        if (navPill && navPill.hoverOpen !== undefined && !navPill.pinned) navPill.hoverOpen = false;
        navOpened = null;
        navPill = null;
        navItem = null;
        navLevel = "bar";
        navActive = false;
        navQuiet = false;
    }
    function toggleNav() { if (navActive) stopNav(); else startNav() }
    // a key in a card the mouse opened (PillBox.keyToNav: Tab, an arrow it doesn't use): the navigation
    // starts there, from where you are in it (the field you clicked into: ↓ goes on to what's under it,
    // the search's results), else its first stop; the key then moves as it would. Quiet: no outline
    // round the card (you know which one it is: you opened it); the focused element's ring only
    property bool navQuiet: false
    function navFromMouse(key) {
        const f = navKeys.Window.activeFocusItem;
        startNav();
        if (!navActive || !navPill?.open) return;
        navEnterLater.stop();
        navQuiet = true;
        const list = navElements();
        const at = f ? list.find(e => e === f || isInside(f, e)) : null;
        navLevel = "card";
        if (at) { navItem = navRep(at, list); navKeys.forceActiveFocus(); navKey(key) }
        else { navItem = navInto(list, navPill.navFocusHint ?? null) ?? navRep(list[0] ?? null, list); navKeys.forceActiveFocus() }
    }
    onNavLevelChanged: if (navLevel === "bar") navQuiet = false
    function navFocus(p) {
        if (navOpened && navOpened !== p) { const o = navOpened; navOpened = null; o.close() }   // opened from here: close it on the way
        if (navPill && navPill !== p && navPill.hoverOpen !== undefined && !navPill.pinned) navPill.hoverOpen = false;
        navPill = p;
        stage.scrollToShow(p);
        navLast = p;
        navLevel = "bar";
        navItem = null;
        // (a side bar: the pill folds out instead, CardPill.folded; the arrow into the screen opens the peek)
        if (navPeek && p.hasPeek && !vertical) p.hoverOpen = true;
        Qt.callLater(() => navKeys.forceActiveFocus());   // a peek may have taken the focus
    }
    function navMove(d) {
        const list = navList();
        if (!list.length) return stopNav();
        const i = list.indexOf(navPill);
        navFocus(list[((i < 0 ? 0 : i + d) + list.length) % list.length]);
    }

    // ── inside a card: what can be used there, found in its view as it is now ──
    // a slider is anything with navAdjust(d): ←/→ move it a step (elements/Slider, sound, the seek bar)
    function isSlider(it) { return typeof it.navAdjust === "function" }
    function isField(it) { return it.readOnly !== undefined && it.cursorVisible !== undefined && typeof it.selectAll === "function" }
    // a group (a calendar's days): one stop for Tab and for the arrows from outside, landing on
    // its current member; inside it the member's own keys move. An element of one has
    // navGroup (any value shared by its members) and navGroupHere (the current one)
    function navRep(it, list) {
        if (!it || it.navGroup === undefined || it.navGroup === null) return it;
        return list.find(x => x.navGroup === it.navGroup && x.navGroupHere) ?? list.find(x => x.navGroup === it.navGroup) ?? it;
    }
    // an element's own keys: navOwnKey(key) → whether it used it (moved the current member of its
    // group), or an item to go into (the agenda's ← → the calendar's grid: its current member)
    function navOwn(k) {
        const it = navItem, o = navOwner(it, "navOwnKey");
        const r = o && typeof o.navOwnKey === "function" ? o.navOwnKey(k) : false;
        if (!r) return false;
        if (r !== true) {
            // (the group it names, else the first one inside it)
            const to = navInto(navElements(), r);
            if (to) navItem = to;
            return true;
        }
        Qt.callLater(() => {   // once the group has followed: on its current member, said aloud
            const now = navRep(it, navElements());
            if (now !== navItem) navItem = now; else navSay();
        });
        return true;
    }
    function isClickable(it) { return it.cursorShape === Qt.PointingHandCursor && it.pressed !== undefined && typeof it.clicked === "function" }
    // the item that has this hook: the focused one, or up to the element it's part of (a Chip's
    // mouse area → the Chip, where a pill can add `navUseGoesTo` / `navOwnKey`)
    function navOwner(it, name) {
        for (let a = it, n = 0; a && n < CardNavigation.MAX_DEPTH; a = a.parent, n++) {
            if (a[name] !== undefined) return a;
            if (a.a11ySpeaks === true) break;
        }
        return null;
    }
    // after the card changed by itself (a key of its own: a form opened, a view closed): a field
    // that took the keyboard is typed in; the focused one gone → where the card says
    // (navFocusHint, an item: its first one), else its first; in a group, on its current member
    function navResync() {
        if (!navActive || navLevel === "bar" || !navPill?.open) return;
        const list = navElements();
        const typing = list.find(e => isField(e) && e.activeFocus);
        if (typing) { navItem = typing; navLevel = "typing"; return }
        navLevel = "card";
        if (!list.includes(navItem)) {
            navItem = navInto(list, navPill.navFocusHint ?? null) ?? navRep(list[0] ?? null, list);
        } else {
            const now = navRep(navItem, list);
            if (now !== navItem) navItem = now;
        }
        navKeys.forceActiveFocus();
    }
    // the one to land on in `target` (an item, or a group's navGroup): the group's current member,
    // else the first one inside it
    function navInto(list, target) {
        if (!target) return null;
        const to = list.find(e => e.navGroup === target) ?? list.find(e => e === target || isInside(e, target));
        return to ? navRep(to, list) : null;
    }
    // the element a navigation stop stands for (a theme row for its mouse area), else the stop itself
    function speaker(it) { for (let a = it, n = 0; a && n < CardNavigation.MAX_DEPTH; a = a.parent, n++) if (a.a11ySpeaks === true) return a; return it }
    function isInside(it, outer) { for (let a = it, n = 0; a && n < CardNavigation.MAX_DEPTH; a = a.parent, n++) if (a === outer) return true; return false }
    function flickableOf(it) { for (let a = it.parent, n = 0; a && n < CardNavigation.MAX_DEPTH; a = a.parent, n++) if (a.contentY !== undefined && a.contentItem !== undefined) return a; return null }
    // on show: not faded out, and inside every clipping parent up to the view. In a scrolling list
    // (a Flickable) the rows scrolled away count too: focusing one scrolls it in (navItem below)
    function onShow(it, view, strict) {
        const inList = !strict && flickableOf(it) !== null;
        const c = it.mapToItem(null, it.width / 2, it.height / 2);
        for (let a = it, n = 0; a && n < CardNavigation.MAX_DEPTH; a = a.parent, n++) {
            if (a.opacity < 0.05) return false;
            if (!inList && (a.clip || a === view)) {
                const o = a.mapToItem(null, 0, 0);
                if (c.x < o.x || c.y < o.y || c.x > o.x + a.width || c.y > o.y + a.height) return false;
            }
            if (a === view) break;
        }
        return it.width > 0 && it.height > 0;
    }
    // a screen reader hears where the navigation is: the focus stays on navKeys, so it says it
    function navSay() {
        if (!navActive) return;
        // a field that has the keyboard itself (the launcher's search): Orca says it already
        if (navItem && isField(navItem) && navItem.activeFocus) return;
        const t = navSpoken();
        if (t) navKeys.Accessible.announce(t, Accessible.Assertive);
    }
    function navSpoken() {   // what a screen reader hears for where the keyboard is (and ipc bar navKey says)
        const t = Accessibility.spoken(navItem ?? navPill);
        // a list's row (CardList): its place in it too, "3 of 8"
        const at = navItem && navPill?.view ? CardNavigation.position(navItem, navElements(), navPill.view) : null;
        return t && at ? t + ", " + Language.t("bar.of", { index: at.index, count: at.count }) : t;
    }
    onNavPillChanged: Qt.callLater(navSay)
    onNavItemChanged: {   // scroll a list so the focused row is in view (and say it)
        Qt.callLater(navSay);
        const f = navItem ? flickableOf(navItem) : null;
        if (!f) return;
        const y = navItem.mapToItem(f.contentItem, 0, 0).y, h = navItem.height;
        let to = f.contentY;
        if (y < f.contentY) to = y - 4;
        else if (y + h > f.contentY + f.height) to = y + h - f.height + 4;
        f.contentY = Math.max(f.originY ?? 0, Math.min(to, (f.originY ?? 0) + Math.max(0, f.contentHeight - f.height)));
    }
    function navElements() {
        const view = navPill?.open ? navPill.view : null;
        if (!view) return [];
        const out = [];
        const walk = it => {
            if (!it || !it.visible) return;
            if (isSlider(it)) { if (it.enabled !== false && onShow(it, view)) out.push(it); return }
            if (isField(it)) { if (!it.readOnly && onShow(it, view)) out.push(it); return }
            if (((isClickable(it) && it.enabled) || it.navStop === true) && onShow(it, view)) out.push(it);
            for (const c of it.children) walk(c);
        };
        // a part of the card that holds the keyboard while it's there (a drop-down's open list): only it
        const modal = navPill.navModal ?? null;
        walk(modal && modal.visible ? modal : view);
        // where it is; in a scrolling list where it is in the list (rows scrolled away above stay in order)
        const at = it => {
            const f = flickableOf(it);
            if (!f) return it.mapToItem(null, it.width / 2, it.height / 2);
            const o = f.mapToItem(null, 0, 0), q = it.mapToItem(f.contentItem, it.width / 2, it.height / 2);
            return Qt.point(o.x + q.x, o.y + q.y);
        };
        // in the card layout elements (CardList, CardRow, CardColumns, CardGrid): their order first;
        // else top to bottom, left to right
        // (one inside another, a trip's reminder button in the trip, a theme's variant chips in its
        // row: after it; "inside" counts from the element a screen reader names, the row, not its mouse area)
        // (CardNavigation.sorted, not .sort(): this comparison isn't quite consistent, and Qt's .sort() can
        // then run for ever)
        return CardNavigation.sorted(out.map(it => ({ it: it, p: at(it) })),
                  (a, b) => CardNavigation.compare(a.it, b.it, view) ?? (isInside(a.it, speaker(b.it)) && !isInside(b.it, speaker(a.it)) ? 1
                                : isInside(b.it, speaker(a.it)) && !isInside(a.it, speaker(b.it)) ? -1
                                : Math.abs(a.p.y - b.p.y) > 6 ? a.p.y - b.p.y : a.p.x - b.p.x))
                  .map(e => e.it);
    }
    // ↓ (pin: Enter / Space) on the bar: into its card, opened pinned first unless it's peeking
    function navEnterCard(pin) {
        if (!navPill) return;
        // a button pill, or a card pill with nothing to show now (a tray app without a menu): a click
        if (navPill.peek === undefined || (!navPill.hasPeek && !navPill.hasFull)) { if (pin) navPress(navPill); return }
        // a side bar, folded out: the arrow into the screen opens the peek first (keyboardPeek), as
        // moving onto the folded-out part does; the next one goes into it
        if (vertical && !pin && navPeek && navPill.hasPeek && !navPill.open) { navPill.hoverOpen = true; return }
        if (!navPill.open || (pin && !navPill.pinned)) {
            navOpened = navPill;
            navPill.pin();
            navKeys.forceActiveFocus();
            navEnterLater.restart();   // once its view has opened (the hover one may still be fading out)
            return;
        }
        const list = navElements();
        if (!list.length) {   // nothing to step to (weather, system): a screen reader hears what it shows
            const t = navPill.accessibleSummary || Accessibility.textOf(navPill.view);
            if (t) navKeys.Accessible.announce(t, Accessible.Assertive);
            return;
        }
        navLevel = "card";
        const view = navPill.view;
        // where the card says (navFocusHint: the calendar's day), else the first one on screen, not a row scrolled away
        navItem = navInto(list, navPill.navFocusHint ?? null) ?? navRep(list.find(it => onShow(it, view, true)) ?? list[0], list);
        navKeys.forceActiveFocus();
    }
    // (only while still on the bar: a ↓ quicker than it went into the card already, and moved on there)
    Timer { id: navEnterLater; interval: Theme.anim + 60; onTriggered: if (win.navActive && win.navLevel === "bar" && win.navPill?.open) win.navEnterCard(false) }
    // Esc in a card: back one step inside it first, if it has one (navBack(): false, true, or an
    // item to go into: the calendar's event view → its agenda); else back to the bar
    function navEscape() {
        const r = typeof navPill?.navBack === "function" ? navPill.navBack() : false;
        if (!r) return navBackToBar();
        Qt.callLater(() => {
            const list = navElements(), to = r !== true ? navInto(list, r) : null;
            if (to) { navLevel = "card"; navItem = to; navKeys.forceActiveFocus() } else navResync();
        });
    }
    function navBackToBar() {
        navItem = null;
        navLevel = "bar";
        if (navOpened && navOpened.pinned) navOpened.close();   // → back to moving (Connections below)
        navKeys.forceActiveFocus();
    }
    function navModalOn() { return navLevel !== "bar" && !!navPill?.navModal?.visible }
    function navStep(d) {   // the previous / next one in reading order (Tab, ←/→ at a row's end)
        const all = navElements();
        if (!all.length) return navBackToBar();
        // a group counts once, where its first member is (the grid's top left: its last row may
        // come after a column beside it), as its current member
        const grouped = it => it.navGroup !== undefined && it.navGroup !== null;
        const list = all.filter(it => !grouped(it) || all.find(x => x.navGroup === it.navGroup) === it).map(it => navRep(it, all));
        const i = list.indexOf(navRep(navItem, all));
        if (i < 0) { navItem = list[0]; return }
        // a part holding the keyboard (navModal: a drop-down's open list): round and round in it
        if (navModalOn()) { navItem = list[(i + d + list.length) % list.length]; return }
        if (i + d < 0) return navBackToBar();
        navItem = list[Math.min(list.length - 1, i + d)];
    }
    // by direction (a card not built from the card layout elements, or out of them): ↑/↓ the nearest one below / above (sideways counting double), ←/→ the
    // nearest one in the same row (else the previous / next one); towards the bar from the row
    // nearest it (↑ on a top bar, ↓ on a bottom one): the bar
    function navDir(dir) {
        const list = navElements();
        if (!list.length) return navBackToBar();
        if (!list.includes(navItem)) { navItem = list[0]; return }
        const c = it => it.mapToItem(null, it.width / 2, it.height / 2);
        // built from the card layout elements: by their structure (elements/CardNavigation.js); out of the
        // outermost one, or not in one, by where things are (below)
        const where = it => { const o = it.mapToItem(null, 0, 0); return { x: o.x + it.width / 2, y: o.y + it.height / 2, left: o.x, w: it.width } };
        const byStructure = CardNavigation.move(navItem, dir, list, navPill.view, where);
        if (byStructure && byStructure !== "out") { navItem = navRep(byStructure, list); return }
        const here = c(navItem);
        // in a scrolling list: its own rows first (scrolled in as they're reached), then out of it to
        // what's on screen; elsewhere only what's on screen
        const view = navPill.view, list0 = flickableOf(navItem);
        const pool = (inSame) => list.filter(it => it !== navItem && (inSame ? flickableOf(it) === list0 : (list0 === null || flickableOf(it) !== list0) && onShow(it, view, true)))
                                     .map(it => ({ it: it, p: c(it) }));
        const others = list0 ? pool(true) : pool(false);
        const outside = list0 ? pool(false) : [];
        const row = 8;   // centres this close in height count as one row
        if (dir === "up" || dir === "down") {
            const sign = dir === "down" ? 1 : -1;
            let ahead = others.filter(o => (o.p.y - here.y) * sign > row);
            if (!ahead.length) ahead = outside.filter(o => (o.p.y - here.y) * sign > row);
            if (!ahead.length) return dir === win.dirToBar && !navModalOn() ? navBackToBar() : undefined;   // towards the bar
            // the nearest below / above, sideways counting double: in a card with columns (the
            // calendar's month beside its agenda) ↓ stays in its column rather than jumping across
            // to a row there that's a little nearer. Sideways is the gap between the two (0 where they
            // overlap): a full-width row right below a chip at its end is right below it (a theme list)
            const span = it => { const s = speaker(it), o = s.mapToItem(null, 0, 0); return [o.x, o.x + s.width] };
            const mine = span(navItem);
            const gap = o => { const t = span(o.it); return Math.max(0, Math.max(mine[0], t[0]) - Math.min(mine[1], t[1])) };
            // how far: from this one's edge to the other's facing edge (a tall one, a message's text, is as
            // near as its top), sideways counting double
            const vspan = it => { const s = speaker(it), o = s.mapToItem(null, 0, 0); return [o.y, o.y + s.height] };
            const mineV = vspan(navItem);
            const dist = o => { const t = vspan(o.it); return Math.max(0, sign > 0 ? t[0] - mineV[1] : mineV[0] - t[1]) };
            const cost = o => dist(o) + 2 * gap(o);
            // (as near as each other: the one holding the other first, a theme's row before its chips;
            // then the one whose start is nearest this one's start: under a full-width header, a row
            // of buttons is entered at its first, as it's read)
            const holds = (a, b) => isInside(b.it, speaker(a.it)) && !isInside(a.it, speaker(b.it));
            const startGap = o => Math.abs(span(o.it)[0] - mine[0]);
            const best = CardNavigation.sorted(ahead, (a, b) => Math.abs(cost(a) - cost(b)) > 4 ? cost(a) - cost(b)   // (sorted: as above)
                               : holds(a, b) ? -1 : holds(b, a) ? 1 : startGap(a) - startGap(b));
            navItem = navRep(best[0].it, list);
        } else {
            const sign = dir === "right" ? 1 : -1;
            const same = others.concat(outside).filter(o => Math.abs(o.p.y - here.y) <= row && (o.p.x - here.x) * sign > 0);
            if (!same.length) return dir === win.dirToBar && !navModalOn() ? navBackToBar() : navStep(sign);    // (a side bar: towards it)
            same.sort((a, b) => Math.abs(a.p.x - here.x) - Math.abs(b.p.x - here.x));
            navItem = navRep(same[0].it, list);
        }
    }
    // Space / Enter: use it (see the end of the navigation in it)
    function navUse() {
        const it = navItem;
        if (!it) return;
        if (isField(it)) {
            navLevel = "typing";
            it.forceActiveFocus();
            return;
        }
        // a click without a mouse event (Qt can't make one from JS): handlers that look at the
        // button take none as the left one (m?.button ?? Qt.LeftButton)
        // where it leads, read before the click: the click may rebuild it (a list re-sorted)
        const goes = navOwner(it, "navUseGoesTo")?.navUseGoesTo ?? null;
        // Enter and Space both use it, and you stay. An action that closes its card itself (an app
        // opened, a screenshot, a power action) ends the navigation too: the bar lets go of the
        // keyboard, so the app that opens gets it (watched from before the click: it may close at once)
        navUsed = navPill;
        if (goes) { navGoing = goes; navGoingFrom = it }      // (said first: the click may take `it` away)
        if (isClickable(it)) it.clicked(null);
        // the card may have changed (a list rebuilt): stay on it if it's still there
        // and when using it put the keyboard in a field (a form opened: the calendar's new event),
        // typing goes on there
        Qt.callLater(() => {
            const list = win.navElements();
            // navUseGoesTo: an item to go into once used (the calendar's day → its agenda): its first one
            const into = goes?.navReady === false ? null : win.navInto(list, goes);
            if (into) { win.navLevel = "card"; win.navItem = into; navKeys.forceActiveFocus(); return }
            const typing = list.find(e => win.isField(e) && e.activeFocus);
            if (typing) { win.navItem = typing; win.navLevel = "typing"; return }
            // (where it leads isn't there yet, a message loading: wait there, not on the card's first
            // stop, which a screen reader would announce in between)
            if (goes) {
                if (!list.includes(win.navItem)) win.navItem = null;
                navKeys.forceActiveFocus();
                win.navGoing = goes; win.navGoingFrom = win.navItem;
                return;
            }
            // (what was used went away by its own doing, a button that opens a choice: where the card says)
            if (win.navLevel === "card" && !list.includes(win.navItem))
                win.navItem = win.navInto(list, win.navPill?.navFocusHint ?? null) ?? win.navRep(list[0] ?? null, list);
            navKeys.forceActiveFocus();
        });
    }
    // navUseGoesTo's target filled later (trips fetched): on to its first one when its content changes,
    // unless the keyboard has moved on since (or the navigation ended)
    property var navGoing: null
    property var navGoingFrom: null
    function navGoCheck() {
        if (!navGoing) return;
        if (!navActive || navItem !== navGoingFrom) { navGoing = null; return }
        if (navGoing.navReady === false) return;        // (it says when it's ready: a message loading)
        const into = navInto(navElements(), navGoing);
        if (into) { navGoing = null; navLevel = "card"; navItem = into; navKeys.forceActiveFocus() }
    }
    Connections {
        target: win.navGoing
        ignoreUnknownSignals: true          // (a list: its count; anything else: its children)
        function onCountChanged() { Qt.callLater(win.navGoCheck) }
        function onChildrenChanged() { Qt.callLater(win.navGoCheck) }
        function onContentHeightChanged() { Qt.callLater(win.navGoCheck) }
        function onNavReadyChanged() { Qt.callLater(win.navGoCheck) }
    }
    // what using something did to its card, until the next key: closed (an app opened, a power action)
    // → the navigation ends; closed to open again (CardPill.reopening: the ⚙ card turning into All
    // settings) → on into it once it's open
    property var navUsed: null
    Connections {
        target: win.navUsed
        function onOpenChanged() {
            const p = win.navUsed;
            if (!p || !win.navActive) return;
            if (!p.open && !p.reopening) { win.navUsed = null; win.stopNav() }
            // (open again, the ⚙ card become All settings: into it, wherever the keyboard was, once
            // it has opened)
            else if (p.open && win.navPill === p) { win.navUsed = null; win.navLevel = "bar"; win.navItem = null; navEnterLater.restart() }
        }
    }
    function navSlide(d) { navItem.navAdjust(d); Qt.callLater(navSay) }   // (and say its new value)
    // a letter typed while on a field (or on a pill whose open card starts with one, the launcher's
    // search): straight into it, no Space / Enter first. Whether it went somewhere.
    function navType(text) {
        if (!text || text.charCodeAt(0) < 32 || text === "\u007f") return false;
        if (navLevel === "bar" && navPill?.open) {
            const first = navElements()[0];
            if (!first || !isField(first)) return false;
            navLevel = "card";
            navItem = first;
        }
        if (navLevel !== "card" || !navItem || !isField(navItem)) return false;
        navLevel = "typing";
        navItem.forceActiveFocus();
        // with an input method the field only takes the keyboard: a letter put in here would pass it
        // by (a Latin "k" before Japanese). From the next key on, the input method has them
        if (!Accessibility.inputMethod) navItem.insert(navItem.cursorPosition, text);
        return true;
    }
    onNavPeekChanged: if (navActive && navPill && navPill.peek !== undefined && !navPill.pinned && navLevel === "bar") navPill.hoverOpen = navPeek && navPill.hasPeek && !vertical
    Connections {   // its card closed (Esc, a click on the tab): back to moving
        target: win.navOpened
        function onPinnedChanged() {
            if (!win.navOpened || win.navOpened.pinned) return;
            win.navOpened = null;
            if (win.navActive) win.navFocus(win.navPill);
        }
    }
    Connections {   // a field in the open card took the keyboard by itself, later (mail's reply, once its draft
                    // is there): typing in it, the navigation on it
        target: win.navActive && win.navLevel !== "bar" ? navKeys.Window.window : null
        function onActiveFocusItemChanged() {
            const f = navKeys.Window.activeFocusItem;
            if (!f || f === navKeys || !win.navPill?.open || !win.isInside(f, win.navPill.view)) return;
            const there = win.navElements().find(e => e === f && win.isField(e));
            if (there && there !== win.navItem) { win.navItem = there; win.navLevel = "typing" }
        }
    }
    Connections {   // typing ended (the field gave the focus away, e.g. its own Esc): back to moving in the card
        target: win.navLevel === "typing" ? win.navItem : null
        function onActiveFocusChanged() {
            if (win.navLevel !== "typing" || win.navItem.activeFocus) return;
            // where did it go? Another field (Tab in a form): typing there; something else in the card
            // (a chip that takes Tab): moving, from there; else moving, from the field
            Qt.callLater(() => {
                if (win.navLevel !== "typing") return;
                const f = navKeys.Window.activeFocusItem, list = win.navElements();
                const there = f ? list.find(e => e === f || win.isInside(e, f)) : null;
                if (there && win.isField(there)) { win.navItem = there; return }
                win.navLevel = "card";
                if (there) win.navItem = there;
                navKeys.forceActiveFocus();
            });
        }
    }
    Shortcut {   // Esc in a field that doesn't use it itself: stop typing
        sequences: ["Escape"]
        enabled: win.navActive && win.navLevel === "typing"
        onActivated: { win.navLevel = "card"; navKeys.forceActiveFocus() }
    }
    Item {
        id: navKeys
        focus: win.navActive
        // which key is which action: your keys file (elements/KeyMap.qml, keys.json "bar"; h / j / k / l
        // there with vim's preset). A field being typed in has the keyboard itself, so they're letters
        // there. The actions as the keys navKey knows (the IPC's navKey sends those straight)
        readonly property var asKey: ({ "bar.left": Qt.Key_Left, "bar.right": Qt.Key_Right, "bar.up": Qt.Key_Up,
            "bar.down": Qt.Key_Down, "bar.next": Qt.Key_Tab, "bar.previous": Qt.Key_Backtab, "bar.use": Qt.Key_Return,
            "bar.back": Qt.Key_Escape, "bar.nextBar": Qt.Key_F6, "bar.previousBar": win.keyF6Back })
        readonly property var actionKeys: [Qt.Key_Left, Qt.Key_Right, Qt.Key_Up, Qt.Key_Down, Qt.Key_Tab, Qt.Key_Backtab,
            Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space, Qt.Key_Escape, Qt.Key_F6]
        Keys.onPressed: e => {
            if (KeyMap.grab(e)) return;           // (⚙ is waiting for a key to bind: it's that, nothing else)
            const action = KeyMap.action("bar", e);
            const k = navKeys.asKey[action];
            if (k !== undefined && win.navKey(k)) e.accepted = true;
            // in a card, a key that's no action (Home, End, PgUp, + / −: a calendar's days, the map's zoom)
            // goes to the focused element's own keys as itself; the ones the actions stand for only as those
            else if (k === undefined && win.navLevel !== "bar" && !navKeys.actionKeys.includes(e.key) && win.navOwn(e.key)) e.accepted = true;
            else if (!(e.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && win.navType(e.text)) e.accepted = true;
            else if (win.navLevel !== "bar" && win.navPill?.open) {   // the card's own keys (r, j/k, F11 …)
                win.navPill.keyPressed(e);
                if (e.accepted) Qt.callLater(win.navResync);
            }
        }
    }
    // a key while navigating → whether it was used (the IPC's navKey goes through here too)
    // the arrows by the bar's edge: along it (← → on a top or bottom bar, ↑ ↓ on a side bar), and the one
    // pointing away from it (into a card) and back (out of one)
    // (with a screen reader listening, a side bar takes a top bar's keys: the same keys on every bar)
    readonly property bool sideKeys: vertical && !Accessibility.reader
    readonly property int keyBack: sideKeys ? Qt.Key_Up : Qt.Key_Left
    readonly property int keyOn: sideKeys ? Qt.Key_Down : Qt.Key_Right
    readonly property int keyInto: edge === "bottom" ? Qt.Key_Up : !sideKeys ? Qt.Key_Down : edge === "left" ? Qt.Key_Right : Qt.Key_Left
    readonly property string dirToBar: edge === "bottom" ? "down" : !sideKeys ? "up" : edge === "left" ? "left" : "right"
    // F6 / Shift+F6: the keyboard on to the next bar on this screen (shell.qml), as between a window's
    // parts; the IPC's navKey "f6" / "shift+f6" too
    signal navHandOver(int dir)
    readonly property int keyF6Back: -6
    function navKey(k) {
        navUsed = null;                     // (a key: what the last use did is over)
        if (k === Qt.Key_F6 || k === keyF6Back) { navHandOver(k === Qt.Key_F6 ? 1 : -1); return true }
        if (win.navLevel === "bar") {
            // (h / l only as keys.json's bar.left / bar.right: else they're letters, typed into a peek's field)
            if (k === win.keyBack || k === Qt.Key_Backtab) win.navMove(-1);
            else if (k === win.keyOn || k === Qt.Key_Tab) win.navMove(1);
            else if (k === win.keyInto) win.navEnterCard(false);   // into the card, away from the edge
            else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space) win.navEnterCard(true);
            else if (k === Qt.Key_Escape) win.stopNav();
            else return false;
        } else {
            const slider = win.navItem && win.isSlider(win.navItem);
            if (win.navLevel === "typing") { win.navLevel = "card"; navKeys.forceActiveFocus() }   // (the IPC's keys while typing)
            if (win.navOwn(k)) return true;
            if (k === Qt.Key_Up) win.navDir("up");
            else if (k === Qt.Key_Down) win.navDir("down");
            else if (k === Qt.Key_Backtab) win.navStep(-1);
            else if (k === Qt.Key_Tab) win.navStep(1);
            else if (k === Qt.Key_Left) { if (slider) win.navSlide(-1); else win.navDir("left") }
            else if (k === Qt.Key_Right) { if (slider) win.navSlide(1); else win.navDir("right") }
            else if (k === Qt.Key_Space || k === Qt.Key_Return || k === Qt.Key_Enter) win.navUse();
            else if (k === Qt.Key_Escape) win.navEscape();
            else return false;
        }
        return true;
    }
    HyprlandFocusGrab {   // a click outside the bar leaves
        windows: win.windows
        // (none with an input method: the grab stops it composing; losing the keyboard ends it, below)
        active: win.navActive && !win.navClaiming && !Accessibility.inputMethod
        onCleared: win.stopNav()
    }
    readonly property bool navHasKeyboard: navKeys.Window.active
    onNavHasKeyboardChanged: {
        if (!navHasKeyboard && navPressing) navPressNow();
        if (Accessibility.inputMethod && navActive && !navHasKeyboard) navLost.restart();
    }
    Timer {   // (a moment: going exclusive and back flickers)
        id: navLost; interval: 200
        onTriggered: if (win.navActive && !win.navHasKeyboard && !win.navClaiming) win.stopNav()
    }
    // the rings (where things are isn't a binding: polled while shown). Their colour stands out from
    // what's under them: the accent when it does (contrast 3:1 or more, WCAG's for outlines), else the
    // theme's colour that does most (on a pill in its own colour, music's, that's often the dark bg)
    component NavRing: Rectangle {
        id: ring
        property Item target: null
        property int inset: 1
        property color under: Theme.bgSolid
        z: 1000
        color: "transparent"
        border.width: Theme.px(2); border.color: standOut(under)
        function lum(c) {
            const f = v => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
            return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
        }
        function contrast(a, b) { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05) }
        function standOut(bg) {
            if (contrast(Theme.accent, bg) >= 3) return Theme.accent;
            return [Theme.bgSolid, Theme.text, Theme.blue, Theme.purple, Theme.red]
                .reduce((best, c) => contrast(c, bg) > contrast(best, bg) ? c : best);
        }
        signal lost()           // what it marks isn't shown any more (a form closed under it)
        function place() {
            if (!target) return;
            for (let a = target; a; a = a.parent) if (!a.visible) { lost(); return }
            const p = target.mapToItem(win.contentItem, 0, 0);
            x = Math.round(p.x) + inset; y = Math.round(p.y) + inset;
            width = Math.round(target.width) - 2 * inset; height = Math.round(target.height) - 2 * inset;
        }
        Timer { interval: 33; repeat: true; running: ring.visible; triggeredOnStart: true; onTriggered: ring.place() }
    }
    // the focused pill, while its card is closed (an open card is outlined itself): two rings that meet
    // at its edge, one just inside on the pill's own colour, one just outside on the box's, each in a
    // colour that stands out there; on most pills both are the accent, one ring 4 px wide
    NavRing {
        target: win.navPill
        inset: -2
        under: win.navPill?.box ? win.navPill.box.color : Theme.bgSolid
        visible: win.navActive && win.navPill !== null && !win.navPill.open
        radius: Theme.radius + 2
    }
    NavRing {
        target: win.navPill
        inset: 0
        under: win.navPill ? (win.navPill.tabColor?.a > 0 ? win.navPill.tabColor
                              : win.navPill.box ? win.navPill.box.color : Theme.bgSolid) : Theme.bgSolid
        visible: win.navActive && win.navPill !== null && !win.navPill.open
        radius: Theme.radius
    }
    NavRing {   // the focused element in the card (or the part it names: a slider's handle, navRingTarget)
        target: win.navItem?.navRingTarget ?? win.navItem
        inset: -3
        // (not while the card covers itself: navRingHidden, the calendar's key list)
        visible: win.navActive && win.navLevel !== "bar" && win.navItem !== null && !(win.navPill?.navRingHidden ?? false)
        radius: win.navItem?.navRingRadius ?? Theme.px(6)
        onLost: {   // (a form saved and closed): where the card says, else its first
            // (on the way somewhere that isn't there yet, a message loading: wait for it, nothing said)
            if (win.navGoing) { win.navItem = null; win.navGoingFrom = null; return }
            if (win.navLevel === "typing") win.navLevel = "card";
            const list = win.navElements();
            win.navItem = win.navInto(list, win.navPill?.navFocusHint ?? null) ?? win.navRep(list[0] ?? null, list);
            navKeys.forceActiveFocus();
        }
    }
}
