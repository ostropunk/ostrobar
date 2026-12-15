import QtQuick
import Quickshell.Hyprland
import "CardNavigation.js" as CardNavigation

// BarNav: the keyboard on one bar (Bar.qml has one, over everything, for the rings). The pills read where it
// is from their window (navActive, navPill, navLevel, navItem, navQuiet); shell.qml's IPC drives it.
Item {
    id: nav
    required property var win           // the bar's window (Bar.qml)
    required property Item stage        // the rows, laid out as for the top edge
    anchors.fill: parent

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
    Timer { id: navClaim; interval: 250; onTriggered: nav.navClaiming = false }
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
        for (const g of win.boxes) walk(g.pillRow);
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
    Timer { id: navPressSafety; interval: 1000; onTriggered: nav.navPressNow() }
    function startNav() {
        Accessibility.checkReader();
        const list = navList();
        if (!list.length) return;
        // a card or panel pinned open (by a click, a keybind): the keyboard goes into it, as it's
        // what you're looking at; everything else closes
        const pinned = list.find(p => p.pinned === true && p.open) ?? null;
        for (const g of win.boxes) if (!pinned || g !== pinned.box) g.closeAll();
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
        if (navPeek && p.hasPeek && !win.vertical) p.hoverOpen = true;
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
        // (what's compared is worked out once per stop, before: CardNavigation.compareAt)
        const known = new Map();
        return CardNavigation.sorted(out.map(it => ({ it: it, p: at(it), path: CardNavigation.pathOf(it, view, known), by: speaker(it) })),
                  (a, b) => CardNavigation.compareAt(a.it, a.path, b.it, b.path) ?? (isInside(a.it, b.by) && !isInside(b.it, a.by) ? 1
                                : isInside(b.it, a.by) && !isInside(a.it, b.by) ? -1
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
        if (win.vertical && !pin && navPeek && navPill.hasPeek && !navPill.open) { navPill.hoverOpen = true; return }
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
    Timer { id: navEnterLater; interval: Theme.anim + 60; onTriggered: if (nav.navActive && nav.navLevel === "bar" && nav.navPill?.open) nav.navEnterCard(false) }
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
            if (!ahead.length) return dir === nav.dirToBar && !navModalOn() ? navBackToBar() : undefined;   // towards the bar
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
            if (!same.length) return dir === nav.dirToBar && !navModalOn() ? navBackToBar() : navStep(sign);    // (a side bar: towards it)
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
            const list = nav.navElements();
            // navUseGoesTo: an item to go into once used (the calendar's day → its agenda): its first one
            const into = goes?.navReady === false ? null : nav.navInto(list, goes);
            if (into) { nav.navLevel = "card"; nav.navItem = into; navKeys.forceActiveFocus(); return }
            const typing = list.find(e => nav.isField(e) && e.activeFocus);
            if (typing) { nav.navItem = typing; nav.navLevel = "typing"; return }
            // (where it leads isn't there yet, a message loading: wait there, not on the card's first
            // stop, which a screen reader would announce in between)
            if (goes) {
                if (!list.includes(nav.navItem)) nav.navItem = null;
                navKeys.forceActiveFocus();
                nav.navGoing = goes; nav.navGoingFrom = nav.navItem;
                return;
            }
            // (what was used went away by its own doing, a button that opens a choice: where the card says)
            if (nav.navLevel === "card" && !list.includes(nav.navItem))
                nav.navItem = nav.navInto(list, nav.navPill?.navFocusHint ?? null) ?? nav.navRep(list[0] ?? null, list);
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
        target: nav.navGoing
        ignoreUnknownSignals: true          // (a list: its count; anything else: its children)
        function onCountChanged() { Qt.callLater(nav.navGoCheck) }
        function onChildrenChanged() { Qt.callLater(nav.navGoCheck) }
        function onContentHeightChanged() { Qt.callLater(nav.navGoCheck) }
        function onNavReadyChanged() { Qt.callLater(nav.navGoCheck) }
    }
    // what using something did to its card, until the next key: closed (an app opened, a power action)
    // → the navigation ends; closed to open again (CardPill.reopening: the ⚙ card turning into All
    // settings) → on into it once it's open
    property var navUsed: null
    Connections {
        target: nav.navUsed
        function onOpenChanged() {
            const p = nav.navUsed;
            if (!p || !nav.navActive) return;
            if (!p.open && !p.reopening) { nav.navUsed = null; nav.stopNav() }
            // (open again, the ⚙ card become All settings: into it, wherever the keyboard was, once
            // it has opened)
            else if (p.open && nav.navPill === p) { nav.navUsed = null; nav.navLevel = "bar"; nav.navItem = null; navEnterLater.restart() }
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
    onNavPeekChanged: if (navActive && navPill && navPill.peek !== undefined && !navPill.pinned && navLevel === "bar") navPill.hoverOpen = navPeek && navPill.hasPeek && !win.vertical
    Connections {   // its card closed (Esc, a click on the tab): back to moving
        target: nav.navOpened
        function onPinnedChanged() {
            if (!nav.navOpened || nav.navOpened.pinned) return;
            nav.navOpened = null;
            if (nav.navActive) nav.navFocus(nav.navPill);
        }
    }
    Connections {   // a field in the open card took the keyboard by itself, later (mail's reply, once its draft
                    // is there): typing in it, the navigation on it
        target: nav.navActive && nav.navLevel !== "bar" ? navKeys.Window.window : null
        function onActiveFocusItemChanged() {
            const f = navKeys.Window.activeFocusItem;
            if (!f || f === navKeys || !nav.navPill?.open || !nav.isInside(f, nav.navPill.view)) return;
            const there = nav.navElements().find(e => e === f && nav.isField(e));
            if (there && there !== nav.navItem) { nav.navItem = there; nav.navLevel = "typing" }
        }
    }
    Connections {   // typing ended (the field gave the focus away, e.g. its own Esc): back to moving in the card
        target: nav.navLevel === "typing" ? nav.navItem : null
        function onActiveFocusChanged() {
            if (nav.navLevel !== "typing" || nav.navItem.activeFocus) return;
            // where did it go? Another field (Tab in a form): typing there; something else in the card
            // (a chip that takes Tab): moving, from there; else moving, from the field
            Qt.callLater(() => {
                if (nav.navLevel !== "typing") return;
                const f = navKeys.Window.activeFocusItem, list = nav.navElements();
                const there = f ? list.find(e => e === f || nav.isInside(e, f)) : null;
                // (one that has the keyboard: not the same field, let go of to the box round it)
                if (there && nav.isField(there) && there.activeFocus) { nav.navItem = there; return }
                nav.navLevel = "card";
                if (there) nav.navItem = there;
                navKeys.forceActiveFocus();
            });
        }
    }
    Shortcut {   // Esc in a field that doesn't use it itself: stop typing
        sequences: ["Escape"]
        enabled: nav.navActive && nav.navLevel === "typing"
        onActivated: { nav.navLevel = "card"; navKeys.forceActiveFocus() }
    }
    Item {
        id: navKeys
        focus: nav.navActive
        // which key is which action: your keys file (elements/KeyMap.qml, keys.json "bar"; h / j / k / l
        // there with vim's preset). A field being typed in has the keyboard itself, so they're letters
        // there. The actions as the keys navKey knows (the IPC's navKey sends those straight)
        readonly property var asKey: ({ "bar.left": Qt.Key_Left, "bar.right": Qt.Key_Right, "bar.up": Qt.Key_Up,
            "bar.down": Qt.Key_Down, "bar.next": Qt.Key_Tab, "bar.previous": Qt.Key_Backtab, "bar.use": Qt.Key_Return,
            "bar.back": Qt.Key_Escape, "bar.nextBar": Qt.Key_F6, "bar.previousBar": nav.keyF6Back })
        readonly property var actionKeys: [Qt.Key_Left, Qt.Key_Right, Qt.Key_Up, Qt.Key_Down, Qt.Key_Tab, Qt.Key_Backtab,
            Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space, Qt.Key_Escape, Qt.Key_F6]
        Keys.onPressed: e => {
            if (KeyMap.grab(e)) return;           // (⚙ is waiting for a key to bind: it's that, nothing else)
            const action = KeyMap.action("bar", e);
            const k = navKeys.asKey[action];
            if (k !== undefined && nav.navKey(k)) e.accepted = true;
            // in a card, a key that's no action (Home, End, PgUp, + / −: a calendar's days, the map's zoom)
            // goes to the focused element's own keys as itself; the ones the actions stand for only as those
            else if (k === undefined && nav.navLevel !== "bar" && !navKeys.actionKeys.includes(e.key) && nav.navOwn(e.key)) e.accepted = true;
            else if (!(e.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && nav.navType(e.text)) e.accepted = true;
            else if (nav.navLevel !== "bar" && nav.navPill?.open) {   // the card's own keys (r, j/k, F11 …)
                nav.navPill.keyPressed(e);
                if (e.accepted) Qt.callLater(nav.navResync);
            }
        }
    }
    // a key while navigating → whether it was used (the IPC's navKey goes through here too)
    // the arrows by the bar's edge: along it (← → on a top or bottom bar, ↑ ↓ on a side bar), and the one
    // pointing away from it (into a card) and back (out of one)
    // (with a screen reader listening, a side bar takes a top bar's keys: the same keys on every bar)
    readonly property bool sideKeys: win.vertical && !Accessibility.reader
    readonly property int keyBack: sideKeys ? Qt.Key_Up : Qt.Key_Left
    readonly property int keyOn: sideKeys ? Qt.Key_Down : Qt.Key_Right
    readonly property int keyInto: win.edge === "bottom" ? Qt.Key_Up : !sideKeys ? Qt.Key_Down : win.edge === "left" ? Qt.Key_Right : Qt.Key_Left
    readonly property string dirToBar: win.edge === "bottom" ? "down" : !sideKeys ? "up" : win.edge === "left" ? "left" : "right"
    // F6 / Shift+F6: the keyboard on to the next bar on this screen (shell.qml), as between a window's
    // parts; the IPC's navKey "f6" / "shift+f6" too
    signal navHandOver(int dir)
    readonly property int keyF6Back: -6
    function navKey(k) {
        navUsed = null;                     // (a key: what the last use did is over)
        if (k === Qt.Key_F6 || k === keyF6Back) { navHandOver(k === Qt.Key_F6 ? 1 : -1); return true }
        if (nav.navLevel === "bar") {
            // (h / l only as keys.json's bar.left / bar.right: else they're letters, typed into a peek's field)
            if (k === nav.keyBack || k === Qt.Key_Backtab) nav.navMove(-1);
            else if (k === nav.keyOn || k === Qt.Key_Tab) nav.navMove(1);
            else if (k === nav.keyInto) nav.navEnterCard(false);   // into the card, away from the edge
            else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space) nav.navEnterCard(true);
            else if (k === Qt.Key_Escape) nav.stopNav();
            else return false;
        } else {
            const slider = nav.navItem && nav.isSlider(nav.navItem);
            if (nav.navLevel === "typing") { nav.navLevel = "card"; navKeys.forceActiveFocus() }   // (the IPC's keys while typing)
            if (nav.navOwn(k)) return true;
            if (k === Qt.Key_Up) nav.navDir("up");
            else if (k === Qt.Key_Down) nav.navDir("down");
            else if (k === Qt.Key_Backtab) nav.navStep(-1);
            else if (k === Qt.Key_Tab) nav.navStep(1);
            else if (k === Qt.Key_Left) { if (slider) nav.navSlide(-1); else nav.navDir("left") }
            else if (k === Qt.Key_Right) { if (slider) nav.navSlide(1); else nav.navDir("right") }
            else if (k === Qt.Key_Space || k === Qt.Key_Return || k === Qt.Key_Enter) nav.navUse();
            else if (k === Qt.Key_Escape) nav.navEscape();
            else return false;
        }
        return true;
    }
    HyprlandFocusGrab {   // a click outside the bar leaves
        windows: win.windows
        // (none with an input method: the grab stops it composing; losing the keyboard ends it, below)
        active: nav.navActive && !nav.navClaiming && !Accessibility.inputMethod
        onCleared: nav.stopNav()
    }
    readonly property bool navHasKeyboard: navKeys.Window.active
    onNavHasKeyboardChanged: {
        if (!navHasKeyboard && navPressing) navPressNow();
        if (Accessibility.inputMethod && navActive && !navHasKeyboard) navLost.restart();
    }
    Timer {   // (a moment: going exclusive and back flickers)
        id: navLost; interval: 200
        onTriggered: if (nav.navActive && !nav.navHasKeyboard && !nav.navClaiming) nav.stopNav()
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
            const p = target.mapToItem(ring.parent, 0, 0);
            x = Math.round(p.x) + inset; y = Math.round(p.y) + inset;
            width = Math.round(target.width) - 2 * inset; height = Math.round(target.height) - 2 * inset;
        }
        Timer { interval: 33; repeat: true; running: ring.visible; triggeredOnStart: true; onTriggered: ring.place() }
    }
    // the focused pill, while its card is closed (an open card is outlined itself): two rings that meet
    // at its edge, one just inside on the pill's own colour, one just outside on the box's, each in a
    // colour that stands out there; on most pills both are the accent, one ring 4 px wide
    NavRing {
        target: nav.navPill
        inset: -2
        under: nav.navPill?.box ? nav.navPill.box.color : Theme.bgSolid
        visible: nav.navActive && nav.navPill !== null && !nav.navPill.open
        radius: Theme.radius + 2
    }
    NavRing {
        target: nav.navPill
        inset: 0
        under: nav.navPill ? (nav.navPill.tabColor?.a > 0 ? nav.navPill.tabColor
                              : nav.navPill.box ? nav.navPill.box.color : Theme.bgSolid) : Theme.bgSolid
        visible: nav.navActive && nav.navPill !== null && !nav.navPill.open
        radius: Theme.radius
    }
    NavRing {   // the focused element in the card (or the part it names: a slider's handle, navRingTarget)
        target: nav.navItem?.navRingTarget ?? nav.navItem
        inset: -3
        // (not while the card covers itself: navRingHidden, the calendar's key list)
        visible: nav.navActive && nav.navLevel !== "bar" && nav.navItem !== null && !(nav.navPill?.navRingHidden ?? false)
        radius: nav.navItem?.navRingRadius ?? Theme.px(6)
        onLost: {   // (a form saved and closed): where the card says, else its first
            // (on the way somewhere that isn't there yet, a message loading: wait for it, nothing said)
            if (nav.navGoing) { nav.navItem = null; nav.navGoingFrom = null; return }
            if (nav.navLevel === "typing") nav.navLevel = "card";
            const list = nav.navElements();
            nav.navItem = nav.navInto(list, nav.navPill?.navFocusHint ?? null) ?? nav.navRep(list[0] ?? null, list);
            navKeys.forceActiveFocus();
        }
    }
    // Tab in a field being typed in that the field doesn't use itself (mail's fields, the
    // launcher's do): on to the next one in the card's order, not Qt's own (which doesn't follow
    // the screen: the calendar's title went to "Today")
    function tabFromField(e) {
        if (!nav.navActive || nav.navLevel !== "typing" || (e.key !== Qt.Key_Tab && e.key !== Qt.Key_Backtab)) return;
        nav.navLevel = "card";
        navKeys.forceActiveFocus();
        nav.navStep(e.key === Qt.Key_Tab && !(e.modifiers & Qt.ShiftModifier) ? 1 : -1);
        e.accepted = true;
    }
}
