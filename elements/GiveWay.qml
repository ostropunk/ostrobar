import QtQuick
import QtQml

// GiveWay: a bar (Bar.qml) whose rows want more room than there is: what gives way, and back once there's room.
Item {
    id: fit
    required property var win           // the bar's window (Bar.qml)
    required property Item stage        // its rows: need, how wide they want to be
    // the rows, the Repeaters that make their boxes and the models of those, and the ⋯ at their inner ends
    required property Item leftSection
    required property Item centerSection
    required property Item rightSection
    required property Repeater leftRep
    required property Repeater centerRep
    required property Repeater rightRep
    required property RowBoxes leftBoxes
    required property RowBoxes centerBoxes
    required property RowBoxes rightBoxes
    required property Item leftMoreBox
    required property Item rightMoreBox
    // the second row's sections, and all in one when they don't fit side by side
    required property Item moreLeft
    required property Item moreCenter
    required property Item moreRight
    required property Item moreFlow
    readonly property real need: stage.need
    property bool scrolling: false          // every step taken and still too wide
    visible: false

    // ───────── a screen too narrow for the rows: config.json's "giveWay", one step at a time ─────────
    // First the optional pills give way (cava: `optional`, a setting): `yielded`, they shrink away and
    // rest. Then config.json's steps: "shrink <pill>" (its short form: `compact`) or "hide <name>": a
    // box's name ("lockKeys") or a pill's type ("phone"), and either way the whole box moves to the
    // second row (a box is a group you made: it stays together). While the rows (as pills, an open card
    // doesn't count) are wider than the bar, the next step is taken; a step comes back once the bar has
    // the room it saved (an optional pill: all of its width), plus a little, so nothing flickers.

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
            if (boxes.length && !stage.scrollFirst) out.push({ move: boxes });
        }
        if (stage.scrollFirst) return out;        // ("overflow": "scroll": no second row, it scrolls instead)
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
            const autos = fit.giveWay.slice(0, fit.taken).filter(st => st.auto).map(st => `"hide ${st.move[0].name}"`);
            if (autos.join() === fit.lastAutos) return;
            fit.lastAutos = autos.join();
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
    Timer { id: placeLater; interval: 0; onTriggered: fit.placeBoxes(fit.homeBoxes()) }
    // boxes that just moved are shown again once frames without them are drawn (placeBoxes): two, the
    // first can have been on its way already. A bar nobody sees draws none: they wait till it's seen
    property var justMoved: []
    property bool centreStale: false        // … and the centre's boxes made anew then
    property int framesLeft: 0
    function showMoved() { framesLeft = 2; stage.Window.window?.update() }
    Connections {
        target: fit.framesLeft > 0 ? stage.Window.window : null
        function onFrameSwapped() {
            if (--fit.framesLeft > 0) { stage.Window.window.update(); return }
            const boxes = fit.justMoved, centre = fit.centreStale;
            fit.justMoved = []; fit.centreStale = false;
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
        model: fit.giveWay.filter(st => st.yieldPill).map(st => st.yieldPill)
        delegate: Connections {
            required property var modelData
            target: modelData
            function onShownChanged() { fit.optionalShown(modelData) }
        }
    }
    function optionalShown(p) {
        if (!p.shown) return;
        const i = giveWay.findIndex(st => st.yieldPill === p);
        if (i < taken || i < 0) return;                  // (already held back)
        if (fit.need - p.width + p.naturalWidth <= win.along) return;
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
    readonly property real rowsWidth: stage.width
    onRowsWidthChanged: { flapped = ({}); settle(120) }      // (another width: every step on trial again)
    Timer {
        id: fitTimer
        interval: 120
        onTriggered: {
            if (fit.needBefore > 0) {             // what the last step saved (an optional pill: all its width)
                const s = fit.saved.slice(), st = fit.giveWay[fit.taken - 1];
                s[fit.taken - 1] = Math.max(0, fit.needBefore - fit.need, st?.yieldPill?.naturalWidth ?? 0); fit.saved = s;
                fit.needBefore = 0;
            }
            if (fit.need > win.along && fit.taken < fit.giveWay.length) {
                // (back less than 3 s ago: it flaps; from now on it comes back only for what it saves)
                if (Date.now() - (fit.backAt[fit.taken] ?? 0) < 3000)
                    fit.flapped = Object.assign({}, fit.flapped, { [fit.taken]: true });
                fit.needBefore = fit.need; fit.taken++; fit.applyGiveWay(); fit.settle(400);
            } else if (fit.taken > 0) {
                // back as many steps at once as the room they saved fits (a wider screen: all at once)
                let n = fit.taken, room = win.along - fit.need - 24;
                while (n > 0 && room >= fit.giveBack(n - 1)) { room -= fit.giveBack(n - 1); n-- }
                if (n < fit.taken) {
                    const at = Object.assign({}, fit.backAt);
                    for (let k = n; k < fit.taken; k++) at[k] = Date.now();
                    fit.backAt = at;
                    fit.taken = n; fit.saved = fit.saved.slice(0, n); fit.applyGiveWay(); fit.settle(400);
                }
            }
            // every step taken and still too wide: the bar scrolls
            fit.scrolling = fit.need > win.along && fit.taken >= fit.giveWay.length;
        }
    }
    Item { id: reorderHold; visible: false }     // (placeBoxes: a box passes through here to go last)
}
