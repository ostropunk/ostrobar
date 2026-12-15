import QtQuick
import Quickshell.Hyprland
import "SideGlyph.js" as SideGlyph

// A pill of a PillBox that opens something: an icon/count in the box (`tab`), a view while
// hovered (`peek`) and one while pinned by a click (`full`; without one the peek stays, at the
// full size). Each view is shown by the PillBox in one of two styles:
//   "card"  : a card growing out of the whole box, every pill a tab along its top and this
//             one merged into the card
//   "panel" : a panel under the bar, joined by a bridge to this pill
// Pills are self-contained: put one in any PillBox, in any order, next to any others.
//
//   CardPill {
//       tab: Row { height: parent.height; Text { … } }
//       peek: Item { … }      peekWidth: Theme.card("S"); peekHeight: 300          (peekStyle: "card")
//       full: Item { … }      fullWidth: Theme.card("XL"); fullHeight: Theme.px(640); fullStyle: "panel"
//       onKeyPressed: e => …   // while it has the keyboard; Esc closes unless accepted
//       onClicked: m => …      // on the tab; set m.accepted to skip the pin/unpin
//   }
// Views get the full size of their card/panel as their parent: bind width/height to `parent`
// (or to peekWidth…). Its own logic (functions, Connections, …) can go inside it too.
Item {
    id: pill
    property var box: null                 // set by the PillBox
    readonly property var window: box ? box.window : null
    property alias tab: tabSlot.data
    readonly property Item tabItem: tabSlot   // (what the tab shows)
    property int acceptedButtons: Qt.LeftButton
    property int tabWidth: -1               // ≥ 0: the tab this wide (else it fits its content)
    property int tabInset: Theme.tabInset             // where the tab's content starts
    property bool canOpen: true             // false: hovering doesn't open it (a button in its view);
                                            // without a peek, hovering never does (click only)
    // morph: true — the card grows out of this pill alone (music): the framework draws the pill in its
    // tabColor (else the box's colour), grows it into the card while the other tabs stay put, and
    // fades the tab content out (and back once the card has shrunk). The view is on show while
    // closed too, over the pill: it places itself from `tabRect` (where the pill is now) and
    // `bodyRect` (the open card's room, at its final size, against the bar's edge). The pill must
    // sit at the edge the card grows away from (last in a box growing right, first in one growing
    // left); elsewhere it opens as a normal card, with a warning.
    property bool morph: false
    readonly property bool morphing: morph && box !== null && box.canMorph(pill)
    // (a side bar never morphs: its card is beside the bar, PillBox.beside; nothing misplaced there)
    readonly property bool misplaced: morph && box !== null && !box.turned && box.tabs.length > 0 && !box.canMorph(pill)
    onMisplacedChanged: if (misplaced) misplacedTimer.restart()   // once the box has settled (pills arrive one by one)
    Timer { id: misplacedTimer; interval: 1000; onTriggered: if (pill.misplaced) console.warn(`${box.grow === "center" ? "in a centred box" : "put it " + (box.grow === "left" ? "first" : "last") + " in its box"}: its card grows over the other pills, so it opens as a normal card, without the morph`) }
    // the pill drawn by the framework is up (closed, or its own card is open), not a plain tab
    readonly property bool morphShown: morphing && (!box.cardShown || box.current === pill)
    readonly property bool flipped: box?.flipped ?? false
    // in the view's coordinates (live: they follow the animation)
    readonly property rect tabRect: morphing
        ? Qt.rect(box.grow === "left" ? morphArea.width - width : 0, flipped ? morphArea.height - height : 0, width, height)
        : Qt.rect(0, 0, width, height)
    readonly property rect bodyRect: {
        const w = Math.max(width, viewWidth), h = viewHeight;
        if (!morphing) return Qt.rect(0, 0, w, h);
        return Qt.rect(box.grow === "left" ? morphArea.width - w : 0, flipped ? morphArea.height - h : 0, w, h);
    }
    readonly property Item morphArea: morphView
    property bool shown: true               // in the box at all (see ButtonPill.shown)
    property var dateTime: null             // its own times and dates over config.json's (DateTime.qml)
    property var units: null                // its own units over config.json's (Units.qml)
    property bool compact: false            // the bar's "giveWay": its short form (see ButtonPill)
    // on a side bar: its text too, in rows (Glyph), or its glyphs alone (the default). Its
    // <Name>Config.json "sideText", the user's in config.json { "<pill>": { "sideText": true } } or
    // ⚙ → Pills (ConfigBox sets it). glyphOnly: for a tab that draws text of its own (music's title)
    property bool sideText: false
    readonly property bool glyphOnly: upright && !sideText
    // ── a side bar: hovered (or the keyboard on it), the whole pill folds out sideways over the screen,
    // laid out as on a top bar, its text included; its place on the bar stays as it is. Moving onto the
    // folded-out part opens its peek (as resting on it does on a top bar), so does the arrow into the
    // screen; a click pins it, as on the tab ──
    readonly property bool navOn: (window?.navActive ?? false) && window.navPill === pill && window.navLevel === "bar"
    // (it asks; its box holds the fold while the pointer is on the tab or the fold: PillBox.foldPill)
    // clickStop: with no card to show (no peek, no full view), still a keyboard stop, Enter a click
    // (a tray app without a menu: its action)
    property bool clickStop: false
    // folds: false for a pill whose tab says it all (a tray icon): it doesn't fold out
    property bool folds: true
    readonly property bool foldWanted: turned && folds && mode === 0 && present && (tabHovered || navOn)
    onFoldWantedChanged: if (foldWanted && box) box.foldStart(pill)
    readonly property bool folded: turned && mode === 0 && box !== null && box.foldPill === pill
    // its tab upright in rows (a side bar, not folded out): for a tab that lays itself out (music's)
    readonly property bool upright: turned && !folded
    // how far it folds out, across the screen: its content's width, at least the bar's thickness
    readonly property real foldLength: !folded ? height
        : Math.min((window?.screen?.width ?? 1280) / 2, Math.max(height, Math.ceil(Math.max(0, ...[...tabSlot.children].filter(c => c.visible && !c.fillsTab).map(c => c.implicitWidth || c.width))) + 2 * tabInset))
    property bool optional: false           // first to give way on a narrow screen: then `yielded` (see ButtonPill)
    property bool yielded: false
    visible: present
    property color tabColor: "transparent"   // the tab while nothing is open (e.g. a muted tint)
    property color cardColor: Theme.bgSolid    // its card's background (SL's departure board); the box shows it as see-through as the look's opacity
    property Item peek: null
    property int peekWidth: 0
    property int peekHeight: 0
    property string peekStyle: "card"       // "card" or "panel"
    property bool peekKeyboard: false       // the peek takes the keyboard (a search field)
    property Item full: null
    // lazy views: the same as `peek` / `full`, as a Component (peekView: Component { Item { … } }),
    // built as it opens (or is lent to ⋯) and gone a moment after it closes, so a closed card holds
    // no content: memory, on every monitor's bar. Its state lives in the pill, not in the view.
    property Component peekView: null
    property Component fullView: null
    readonly property bool hasPeek: peek !== null || peekView !== null
    readonly property bool hasFull: full !== null || fullView !== null
    // on a bar or open: its backend keeps polling for it while any of its pills is (Seen.qml)
    readonly property bool seen: visible || mode !== 0
    readonly property bool viewsWanted: mode !== 0
    property bool builtPeek: false
    property bool builtFull: false
    function buildViews() {
        let made = false;
        if (peekView && !peek) { peek = peekView.createObject(pill, { visible: false }); builtPeek = true; made = true }
        if (fullView && !full) { full = fullView.createObject(pill, { visible: false }); builtFull = true; made = true }
        if (made && box) box.place();
    }
    onViewsWantedChanged: if (viewsWanted) { dropViews.stop(); buildViews() } else dropViews.restart()
    Timer {   // after the close's fade (and not on a quick close-and-open)
        id: dropViews
        interval: Theme.anim + 400
        onTriggered: {
            if (pill.viewsWanted) return;
            if (pill.builtPeek && pill.peek) { const v = pill.peek; pill.peek = null; v.destroy() }
            if (pill.builtFull && pill.full) { const v = pill.full; pill.full = null; v.destroy() }
            pill.builtPeek = false; pill.builtFull = false;
        }
    }
    property int fullWidth: peekWidth
    property int fullHeight: peekHeight
    property string fullStyle: "card"
    property string panelAlign: "center"    // BridgeCard.align
    // how it opens, the user's choice (config.json, the pill's entry on the bar: { "phone": { "opensAs":
    // "card" }}; ⚙ → All settings → Pills): "card" (grown out of its box) or "panel" (below the bar),
    // hover and click alike; "" (the default): as the pill's own peekStyle / fullStyle say. Every card
    // pill works both ways: its heading (CardHeading, CardHeaderRow) and keyboard follow `style`
    property string opensAs: ""
    property Item focusItem: null           // gets the keyboard when it opens (else the card/panel)
    property bool needsKeyboard: false      // wants the keyboard even while closed (a reply box)
    property Item popup: null               // shown under its tab, outside the card (notification popups)
    property alias openDelay: pop.openDelay
    property alias closeDelay: pop.closeDelay
    property alias keepGrab: pop.keepGrab
    property bool grabPaused: false         // a dialog of its own is open (Popover.grabPaused)
    // its panel out of the way for a moment, still open (what's in it kept): hidden and clicks going
    // through, e.g. while a colour is picked from the screen under it (⚙'s theme editor). Set
    // grabPaused with it: whatever takes the pointer meanwhile mustn't close the card
    property bool stepAside: false
    // when that dialog closes, Hyprland hands the keyboard back to the last window, not to the
    // bar: the box takes it exclusively for a moment (PillBox.wantsExclusive), then back to normal.
    // The focus grab stays paused until then: going exclusive would clear it and close the card.
    property bool reclaimingKeyboard: false
    onGrabPausedChanged: if (!grabPaused && pinned) { reclaimingKeyboard = true; reclaimTimer.restart() }
    Timer { id: reclaimTimer; interval: 250; onTriggered: pill.endReclaim() }
    // with an input method (no focus grab, below) the bar going back from exclusive gives the keyboard
    // to the window under the pointer (Hyprland's follow_mouse), which closes the card: opened by a
    // keybind with the pointer over a window, it keeps the keyboard until the pointer comes onto it
    // (Esc and the keybind close it meanwhile; a click outside counts once the pointer has been on it)
    function endReclaim() { if (!(Accessibility.inputMethod && pinned && !pop.hovered)) reclaimingKeyboard = false }
    Connections {
        target: pop
        function onHoveredChanged() { if (pop.hovered && pill.reclaimingKeyboard && !reclaimTimer.running) pill.reclaimingKeyboard = false }
        function onPinnedChanged() { if (!pop.pinned && pill.reclaimingKeyboard && !reclaimTimer.running) pill.reclaimingKeyboard = false }
    }
    // take the keyboard now, e.g. a click into a text field of a card that was only hovered: the
    // bar didn't have the keyboard when the click came, so the compositor wouldn't give it
    function claimKeyboard() { reclaimingKeyboard = true; reclaimTimer.restart() }
    property alias pinned: pop.pinned
    property alias hoverOpen: pop.hoverOpen
    readonly property alias popover: pop
    // with an input method (fcitx5, IBus) no Hyprland focus grab at all: while one is on, the input
    // method doesn't compose (Japanese …), and it can stay stuck for every app until it's restarted.
    // A click elsewhere then shows as the bar losing the keyboard: a pinned card closes on that
    readonly property bool barActive: pill.Window.active
    // … and the grab is what gave the bar the keyboard when it opened from a keybind: take it instead
    onPinnedChanged: if (Accessibility.inputMethod && pinned) claimKeyboard()
    onBarActiveChanged: if (Accessibility.inputMethod && !barActive && pinned) lostKeyboard.restart()
    Timer {   // (a moment: the keyboard going exclusive and back flickers)
        id: lostKeyboard; interval: 200
        onTriggered: if (!pill.barActive && pill.pinned && !pill.grabPaused && !pill.reclaimingKeyboard) pill.close()
    }
    default property alias data: holder.data

    // 0 closed · 1 peek (hover) · 2 full (pinned)
    readonly property int mode: pop.pinned ? 2 : pop.hoverOpen ? 1 : 0
    readonly property bool open: mode !== 0
    // false: pinned is the peek as it is (style and size too): for a `full` that opens only some
    // ways (the ⚙ card's "All settings"). Change it while closed
    property bool fullOn: true
    // the room the box's tabs take along the top of this pill's view in mode m (1 peek, 2 full): a plain
    // card has them over its top row; a panel, and a card grown out of its pill (morph), don't
    // (beside a side bar the card is beside the box, the tabs aren't on it: PillBox.beside)
    function topFor(m) { return styleFor(m) === "card" && !morphing && !(box?.beside ?? false) ? Theme.pillHeight : 0 }
    // (on a side bar always a card, beside it: a panel's bridge and its place under the bar are a top
    // or bottom bar's)
    function styleFor(m) { return box?.turned ? "card" : opensAs === "card" || opensAs === "panel" ? opensAs : m === 2 && fullOn ? fullStyle : peekStyle }
    // what's on show; while closing, what was (so it fades out as it was)
    property int shownMode: 0
    readonly property string style: styleFor(mode !== 0 ? mode : shownMode)
    readonly property bool fullShown: (mode !== 0 ? mode : shownMode) === 2 && fullOn
    readonly property Item view: fullShown && full ? full : peek
    // never wider than the screen (less the panel margin either side): a big Size or a small screen
    // (beside a side bar: no wider than the screen beside it, no taller than the bar)
    readonly property int viewWidth: Math.min(fullShown ? fullWidth : peekWidth,
        (box?.turned ? (window?.screen?.width ?? 100000) - (window?.barThick ?? 0) : (window?.width ?? 100000)) - 2 * Theme.panelMargin)
    readonly property int viewHeight: box?.turned ? Math.min(fullShown ? fullHeight : peekHeight, (window?.along ?? 100000) - 2 * Theme.panelMargin)
                                                  : fullShown ? fullHeight : peekHeight
    // the most a view can be tall on this screen (less the panel margin at both ends): a view taller
    // than that on a small screen scrolls its body in a Flickable that tall at most (the capture card)
    readonly property int roomHeight: box?.turned ? (window?.along ?? 100000) - 2 * Theme.panelMargin
        : (window?.screen?.height ?? 100000) - 2 * Theme.panelMargin - (flipped ? Theme.pillHeight : 0)
    readonly property bool tabHovered: ma.containsMouse
    // on the focused monitor: an IPC call or a keybind (calendar open, mail toggle…) acts only on that bar
    readonly property bool here: window?.screen?.name === Hyprland.focusedMonitor?.name

    // for screen readers: what it is ("Weather"); they hear it with what its tab shows ("−1°")
    property string accessibleName: ""
    property string accessibleValue: ""     // what it shows, said aloud (else the tab's text): a long date, not "2026-11-26"
    // a card with nothing to step to (weather): what a screen reader hears on ↓ (else its text, as shown)
    property string accessibleSummary: ""
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    Accessible.name: Accessibility.label(accessibleName || objectName, accessibleValue || Accessibility.textOf(tabSlot))
    Accessible.description: Language.t("bar.opens_a_card")
    Accessible.onPressAction: togglePin()
    signal clicked(var mouse)
    signal cardClicked(var mouse)           // on the open card's background (left pins/unpins unless accepted)
    signal keyPressed(var event)
    signal grabCleared()
    // its box moved to the bar's second row (a narrow screen) and that row closed: the row opens first
    function togglePin() { if (box?.parked && window?.openMoreFor) { window.openMoreFor(pill, () => pill.togglePin()); return } if (pop.togglePin()) takeFocus() }
    function pin() { if (box?.parked && window?.openMoreFor) { window.openMoreFor(pill, () => pill.pin()); return } pop.pin(); takeFocus() }
    // pinned beside the cards open now: a card opened from another (Share's "show") leaves it open
    function pinBeside() { if (box?.parked && window?.openMoreFor) { window.openMoreFor(pill, () => pill.pinBeside()); return } pop.pinBeside(); takeFocus() }
    // open beside the card you're in, which keeps the keyboard (a map showing what that card sent)
    function openBeside() { if (box?.parked && window?.openMoreFor) { window.openMoreFor(pill, () => pill.openBeside()); return } pop.openBeside() }
    // the only card open (the others close), with the grab and the keyboard
    function alone() { pop.alone(); takeFocus() }
    // kept open together with a card in another box (CardGrab): another box opening doesn't close it
    function keptBeside() { return CardGrab.together(pop) }
    // open beside a card it was opened from (openBeside): a pill can make room for that one (the map, narrower and at its edge)
    readonly property bool besideOther: CardGrab.isBeside(pop)
    function takeFocus() { if (box) Qt.callLater(() => box.focusOn(pill)) }
    // it closes only to open again in another view (the ⚙ card turning into All settings): the keyboard
    // navigation stays on it rather than ending (BarNav.qml, navUsed)
    property bool reopening: false
    function focusCard() { if (box) box.focusCard(pill) }   // the keyboard off a field / chip, back on the card
    function close() { pop.unpin() }
    // a click on its fold (PillBox): as one on the tab
    function foldClicked(m) {
        m.accepted = false;
        pill.clicked(m);
        if (!m.accepted && m.button === Qt.LeftButton) pill.togglePin();
    }
    // out of the way for what it starts (an app, a screenshot): closed, hover too
    function dismiss() { pop.pinned = false; pop.hoverOpen = false }

    // ── once it has closed ──
    // gone: closed (or stepped aside) and its closing animation over, however long that is (the look's
    // "animation", reduceMotion); another pill's card open in the box counts too, its own went with it
    readonly property bool gone: (mode === 0 || stepAside) && (!box || box.viewsGone || (box.current !== null && box.current !== pill))
    // fn once it's gone (at once if it is): close() or dismiss() first
    function whenGone(fn) { awaitGone = awaitGone.concat([{ fn: fn }]); tellGone() }
    // fn once the screen shows it gone, for what takes a picture of the screen: a frame without it
    // drawn, then a moment for the compositor, which says nothing when it has put that frame up
    function whenOffScreen(fn) { awaitGone = awaitGone.concat([{ fn: fn, screen: true }]); tellGone() }
    property var awaitGone: []               // waiting for gone: [{ fn, screen }]
    property var awaitFrame: []              // … for the frame, then the compositor
    onGoneChanged: if (gone) Qt.callLater(tellGone)     // (later: fn may open it again, which gone itself follows)
    function tellGone() {
        if (!gone || !awaitGone.length) return;
        const l = awaitGone;
        awaitGone = [];
        awaitFrame = awaitFrame.concat(l.filter(w => w.screen));
        for (const w of l) if (!w.screen) w.fn();
    }
    Connections {
        target: pill.awaitFrame.length ? pill.Window.window : null
        function onFrameSwapped() { if (!composited.running) composited.start() }
    }
    Timer {
        id: composited; interval: 150
        onTriggered: { const l = pill.awaitFrame; pill.awaitFrame = []; for (const w of l) w.fn() }
    }
    Timer {   // (only a safety net: a hidden bar draws no frames, and a card hovered open again doesn't go)
        interval: Theme.anim + 1000
        running: pill.awaitGone.length + pill.awaitFrame.length > 0
        onTriggered: { const l = pill.awaitFrame.concat(pill.awaitGone); pill.awaitFrame = []; pill.awaitGone = []; for (const w of l) w.fn() }
    }

    Connections {   // the grab back from a card beside it that closed (CardGrab): the keyboard too
        target: pop
        function onHandedOffChanged() { if (!pop.handedOff && pop.pinned) pill.takeFocus() }
    }
    Popover {
        id: pop
        window: pill.window
        hoverOpens: Config.hoverPeek            // config.json "hoverPeek": false → cards open on a click only
        // hovering doesn't open over something pinned (here or elsewhere on the bar)
        canOpen: pill.canOpen && pill.hasPeek && !(pill.box && (pill.box.blocked || (pill.box.pinnedPill && pill.box.pinnedPill !== pill)))
        onGrabCleared: pill.grabCleared()
        // (and while the bar is driven by the keyboard: its own grab stands for all, BarNav.qml)
        grabPaused: pill.grabPaused || pill.reclaimingKeyboard || (pill.window?.navActive ?? false)
        grabHeld: Accessibility.inputMethod
    }
    // hovered: the tab, or (while open) whatever it opened
    // (a side bar: the folded-out part, not the tab itself, opens it: the tab only folds it out)
    readonly property bool pointerIn: (turned ? folded && box.foldPointer >= height : tabHovered)
        || (mode !== 0 && box !== null && (styleFor(mode) === "card" ? box.cardHovered : box.panelHovered))
    onPointerInChanged: pop.hover(pointerIn)
    onModeChanged: {
        if (mode !== 0) { shownMode = mode; buildViews() }      // (before the box shows it)
        if (box) box.pillChanged(pill);
    }

    // (fitting its content: the same room on both sides, the inset; it was a fixed 18 px, so a pill with an inset
    // of its own, ⏻'s 12, had 12 on one side and 6 on the other)
    // its width when shown (while it's hidden too: what bringing it back would take)
    // (on a side bar: along it, the tab's upright content's height)
    readonly property bool turned: box?.turned ?? false
    // (its parts' own heights, not where they sit: a part centred on the tab's length made a loop)
    readonly property real tabLength: turned ? Math.ceil(Math.max(0, ...[...tabSlot.children].filter(c => c.visible && !c.fillsTab).map(c => c.implicitHeight || c.height))) : 0
    readonly property real laidWidth: turned ? (bare ? Math.ceil(letter.implicitHeight) : tabLength) + 2 * tabInset
                                     : tabWidth >= 0 ? tabWidth : Math.ceil(tabSpan) + 2 * tabInset
    // (folded out: the length it had on the bar, so nothing there moves)
    property real keptWidth: 0
    onLaidWidthChanged: if (!folded) keptWidth = laidWidth
    Component.onCompleted: keptWidth = laidWidth
    readonly property real naturalWidth: folded ? keptWidth : laidWidth
    // how far the tab's parts reach (as childrenRect, less a TabWheel: it covers the pill, its width)
    readonly property real tabSpan: {
        const kids = [...tabSlot.children].filter(c => !c.fillsTab);
        if (!kids.length) return 0;
        return Math.max(...kids.map(c => c.x + c.width)) - Math.min(...kids.map(c => c.x));
    }
    // a side bar left it nothing (its text off or too long, no glyph): its name's first letter instead
    readonly property bool bare: upright && tabLength === 0 && SideGlyph.lostIn(tabSlot)
    width: Math.round(naturalWidth * reveal)
    height: box?.pillThick ?? Theme.pillHeight
    // coming and going: grows in and shrinks away, as ButtonPill (`present`: still in the box meanwhile)
    property real reveal: shown && !yielded ? 1 : 0
    Behavior on reveal { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
    readonly property bool present: (shown && !yielded) || reveal > 0
    opacity: reveal
    clip: reveal < 1

    Item { id: holder; visible: false }

    Rectangle {   // the tab
        anchors.fill: parent
        topLeftRadius: pill.box ? pill.box.tabRadius(pill, "tl") : 0
        topRightRadius: pill.box ? pill.box.tabRadius(pill, "tr") : 0
        bottomLeftRadius: pill.box ? pill.box.tabRadius(pill, "bl") : 0
        bottomRightRadius: pill.box ? pill.box.tabRadius(pill, "br") : 0
        color: !pill.box || pill.morphShown ? "transparent"
             : pill.box.cardShown && !pill.box.beside ? (pill.box.current === pill ? "transparent" : pill.tabHovered ? Theme.bgHigh : Theme.bgRaised)
             : pill.open && (pill.styleFor(pill.mode) === "panel" || pill.box.beside) ? Theme.bg   // its panel (or card beside a side bar) is open: lift it off a tinted box
             : Theme.see(pill.tabColor)
        Behavior on color { ColorAnimation { duration: Theme.ms(150) } }
    }
    // ── morph: the pill that grows into the card, over the card from this pill to its far edge ──
    Item {
        id: morphGeom
        readonly property var mc: pill.box ? pill.box.card : null
        readonly property real cw: mc ? mc.card.width : pill.width
        readonly property real ch: mc ? mc.card.height : pill.height
        readonly property bool toLeft: pill.box?.grow === "left"
        x: toLeft ? pill.width - cw + (pill.box ? pill.box.tabsWidth - pill.width : 0) : 0
        y: pill.flipped ? pill.height - ch : 0
        width: toLeft ? pill.width - x : cw - (pill.box ? pill.box.tabsWidth - pill.width : 0)
        height: ch
        visible: pill.morphShown
        Rectangle {
            readonly property bool opened: pill.mode !== 0
            // inset from the card's border where it is the card's edge; square towards the other tabs
            readonly property bool edgeL: morphGeom.toLeft || pill.x === 0
            readonly property bool edgeR: !morphGeom.toLeft || (pill.box && pill.x + pill.width >= pill.box.tabsWidth)
            readonly property int i: opened ? 1 : 0
            x: edgeL ? i : 0; y: i
            width: parent.width - x - (edgeR ? i : 0); height: parent.height - 2 * i
            readonly property real r: (pill.box ? pill.box.cardRadius : Theme.radius) - i
            topLeftRadius: edgeL ? r : 0; bottomLeftRadius: edgeL ? r : 0
            topRightRadius: edgeR ? r : 0; bottomRightRadius: edgeR ? r : 0
            color: opened ? Theme.see(pill.cardColor) : pill.tabColor.a > 0 ? pill.tabColor : Theme.see(pill.box ? pill.box.color : Theme.bgSolid)
            // timings by where the colour is going (targetValue), not by mode: a binding on mode can
            // still hold the old mode when the animation starts. Closing: stay the card's colour until
            // the card has mostly shrunk (~98% at 190 ms), then the pill's
            Behavior on color {
                id: shade
                readonly property bool closing: shade.targetValue !== undefined && !Qt.colorEqual(shade.targetValue, Theme.see(pill.cardColor))
                SequentialAnimation {
                    PauseAnimation { duration: Theme.ms(shade.closing ? 190 : 0) }
                    ColorAnimation { duration: Theme.ms(shade.closing ? 110 : 160) }
                }
            }
        }
    }
    Rectangle {   // (folded out) the pill's own background, across the screen beside the bar
        visible: pill.folded
        width: pill.width; height: pill.foldLength
        radius: Theme.radius
        color: Theme.see(pill.box ? pill.box.color : Theme.bgSolid)
        border.width: Math.max(1, Theme.px(1)); border.color: Theme.bgHigh
    }
    Item {
        id: tabSlot
        // on a side bar: the tab's content upright (the bar's stage is on its side), as wide as the bar
        // and as long as it needs; its Glyphs and TabRows stack in rows of sideChars characters
        readonly property int sideChars: pill.upright ? (pill.window?.sideChars ?? 2) : 0
        readonly property bool sideText: pill.sideText
        x: pill.turned ? 0 : pill.tabInset
        // (folded out: as long across the screen as its content, the pill itself as thick as the bar)
        width: pill.turned ? pill.foldLength : implicitWidth
        height: pill.turned ? parent.width : parent.height
        transform: Matrix4x4 { matrix: pill.box ? pill.box.uprightMatrix(tabSlot.width) : Qt.matrix4x4() }
        // its content centred across the bar, from the top (its own placing: a row's y is let go)
        onChildrenChanged: if (pill.turned) Qt.callLater(upright)
        onWidthChanged: if (pill.turned) Qt.callLater(upright)
        function upright() {
            for (const c of children) {
                if (c.fillsTab) continue;       // (a TabWheel covers the tab itself)
                if (c.anchors) { c.anchors.verticalCenter = undefined; c.anchors.centerIn = undefined }
                c.x = Qt.binding(() => Math.round((tabSlot.width - c.width) / 2));
                c.y = Qt.binding(() => pill.folded ? Math.round((tabSlot.height - c.height) / 2) : pill.tabInset);
            }
        }
        // morphing: gone while its card is open, back once the card has shrunk
        opacity: pill.morphShown && pill.mode !== 0 ? 0 : 1
        Behavior on opacity {
            id: tabFade
            enabled: pill.morphing
            SequentialAnimation {
                PauseAnimation { duration: Theme.ms(tabFade.targetValue > 0 ? 190 : 0) }
                NumberAnimation { duration: Theme.ms(tabFade.targetValue > 0 ? 140 : 100) }
            }
        }
    }
    Item {      // (bare) the first letter, upright as the tab's content
        readonly property int sideChars: tabSlot.sideChars
        visible: pill.bare && !pill.folded
        width: tabSlot.width; height: tabSlot.height
        transform: Matrix4x4 { matrix: pill.box ? pill.box.uprightMatrix(tabSlot.width) : Qt.matrix4x4() }
        opacity: tabSlot.opacity
        Glyph {
            id: letter
            icon: true
            x: Math.round((parent.width - width) / 2); y: pill.tabInset
            text: pill.bare ? SideGlyph.letterOf(Language.pillName(pill.objectName) || pill.accessibleName) : ""
        }
    }
    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: pill.acceptedButtons
        cursorShape: Qt.PointingHandCursor
        onClicked: m => {
            m.accepted = false;      // a handler of `clicked` sets this to take the click
            pill.clicked(m);
            if (!m.accepted && m.button === Qt.LeftButton) pill.togglePin();
        }
    }
    // the view while morphing: above the tab's mouse area, so a button of its own in the pill works
    Item {
        id: morphView
        x: morphGeom.x; y: morphGeom.y; width: morphGeom.width; height: morphGeom.height
        visible: pill.morphShown
    }
}
