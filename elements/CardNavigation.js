.pragma library
// How the keyboard moves in a card built from the card layout elements (CardList, CardRow,
// CardColumns, CardGrid): by their structure, as WAI-ARIA's keyboard patterns do (a list: ↑/↓; a
// row, a toolbar: ←/→; panes side by side: ←/→ across, ↑/↓ inside; a grid: all four, keeping the
// column). BarNav.qml asks here first; a stop that isn't in one (a card not built from them yet) is
// moved the old way, by where things are on screen.
//
// Plain functions over items: an item's `cardLayout` ("list", "row", "columns", "grid") makes it a
// container; its cells are its visible children in order (a Repeater isn't one; a ListView's are
// its delegates, top to bottom). A stop is anything the navigation lands on (BarNav.navElements).
// tests/cardnav_test.js runs these with made-up items.

// kinds: "list" (↑/↓), "row" (←/→), "flow" (a row that wraps: ←/→ along, ↑/↓ line to line),
// "columns" (panes side by side), "grid"
// how far up a walk through `.parent` goes at most: an item caught mid-destruction (a card closing under
// the keyboard) mustn't keep a walk going for ever
var MAX_DEPTH = 500

function kind(it) { return it && typeof it.cardLayout === "string" ? it.cardLayout : "" }

function isRepeater(it) { return it.model !== undefined && it.delegate !== undefined && it.count !== undefined && it.contentItem === undefined }

function isListView(c) { return c.contentItem !== undefined && c.contentItem !== null && c.itemAtIndex !== undefined }

// a container's cells, in order: what it lays out
function cells(c) {
    let list = isListView(c)
        ? Array.from(c.contentItem.children).sort((a, b) => a.y - b.y || a.x - b.x)   // a ListView's (a GridView's) delegates
        : Array.from(c.children || []);
    return list.filter(x => x && x.visible !== false && !isRepeater(x));
}

// the cell of c that holds it (it itself, or one of its parents), and its index
// (`known`: a Map of containers' cells already worked out, for many items of one card in one go)
function cellOf(c, it, known) {
    let cs = known ? known.get(c) : undefined;
    if (!cs) { cs = cells(c); if (known) known.set(c, cs) }
    for (let a = it, n = 0; a && a !== c && n < MAX_DEPTH; a = a.parent, n++) {
        const i = cs.indexOf(a);
        if (i >= 0) return { cell: a, i: i };
    }
    return null;
}

// where a stop is: the containers around it, outermost first, each with the index of the cell it's in
// (up to `root`, the card's view, when given)
function pathOf(it, root, known) {
    const out = [];
    for (let a = it ? it.parent : null, n = 0; a && n < MAX_DEPTH; a = a.parent, n++) {
        if (kind(a)) {
            const at = cellOf(a, it, known);
            if (at) out.unshift({ c: a, i: at.i, cell: at.cell });
        }
        if (a === root) break;
    }
    return out;
}

// reading order: by the first container where the two part, its cells in order; null when they're in
// no container together (then where they are on screen decides)
function compare(a, b, root) { return compareAt(a, pathOf(a, root), b, pathOf(b, root)) }

// the same with their paths already worked out: a sort does that once per stop, not twice per
// comparison (each makes a lot of small objects, and Qt's garbage collector at its worst made one sort
// of 39 stops take 29 s, the bar frozen meanwhile: 2026-12-15)
function compareAt(a, pa, b, pb) {
    if (a === b) return 0;
    for (let k = 0; k < Math.min(pa.length, pb.length); k++) {
        if (pa[k].c !== pb[k].c) return null;
        if (pa[k].i !== pb[k].i) return pa[k].i - pb[k].i;
    }
    // the same cell: the one holding the other first (a row before the chips in it)
    if (isInside(b, a)) return -1;
    if (isInside(a, b)) return 1;
    return null;
}

// a sort that always ends: a merge sort, in JavaScript. Array.prototype.sort in Qt's engine is C++
// std::sort, which can run for ever (or past the array) when the comparison isn't consistent (a < b,
// b < c, c < a), and the navigation's are not, quite: structure where there is some, else the screen
// with a few pixels' slack. That hung the bar on a Tab in ⚙'s theme editor (2026-12-12). Stable;
// the same order as .sort() for a consistent comparison. Returns a new array.
function sorted(list, cmp) {
    if (list.length < 2) return list.slice();
    const mid = list.length >> 1, a = sorted(list.slice(0, mid), cmp), b = sorted(list.slice(mid), cmp);
    const out = [];
    let i = 0, j = 0;
    while (i < a.length && j < b.length) out.push(cmp(b[j], a[i]) < 0 ? b[j++] : a[i++]);
    while (i < a.length) out.push(a[i++]);
    while (j < b.length) out.push(b[j++]);
    return out;
}

function isInside(it, outer) { for (let a = it, n = 0; a && n < MAX_DEPTH; a = a.parent, n++) if (a === outer) return true; return false }

// the grid's column count (a Grid's `columns`), else the cells in one row
function columnsOf(c) { return Math.max(1, c.columns > 0 ? c.columns : cells(c).length) }

// the cell index a key leads to in container c from cell i, or -1 when it leads out of c
// (`at`: where an item is, for a flow's lines)
function step(c, i, dir, at) {
    const n = cells(c).length, k = kind(c);
    const vertical = dir === "up" || dir === "down", d = dir === "down" || dir === "right" ? 1 : -1;
    let j = -1;
    if (k === "list" && vertical) j = i + d;
    else if ((k === "row" || k === "columns" || k === "flow") && !vertical) j = i + d;
    else if (k === "flow" && at) j = flowStep(cells(c), i, d, at);
    else if (k === "grid") {
        const cols = columnsOf(c);
        if (vertical) j = i + d * cols;
        else if (Math.floor((i + d) / cols) === Math.floor(i / cols) && i + d >= 0) j = i + d;   // not past the row's end
    }
    return j >= 0 && j < n ? j : -1;
}

// a flow (a row that wraps: chips over several lines): ↑/↓ to the line above / below, the cell
// nearest sideways; -1 past its first / last line
function flowStep(cs, i, d, at) {
    const here = at(cs[i]);
    const ahead = cs.map((x, j) => ({ j: j, p: at(x) })).filter(o => (o.p.y - here.y) * d > 4);
    if (!ahead.length) return -1;
    const lineY = ahead.reduce((b, o) => Math.abs(o.p.y - here.y) < Math.abs(b - here.y) ? o.p.y : b, ahead[0].p.y);
    return ahead.filter(o => Math.abs(o.p.y - lineY) <= 4)
                .reduce((b, o) => Math.abs(o.p.x - here.x) < Math.abs(b.p.x - here.x) ? o : b).j;
}

// the stop to land on inside a cell it moved into. A cell like the one it left (the next theme row
// after a theme row: made by the same delegate, as many cells): the same place in it (its second
// chip → the second). Two rows that only happen to be rows (a card's tabs over its toolbar, a
// timer's presets over its buttons) aren't alike.
// Else by the way it came: from above or the side, the cell's start; from below, its last row (a
// list's last, a grid's last row, at its start); into panes side by side, the pane it's level with.
// `from`: the cell it left (alike: a container of the same kind and the same type as the new one);
// `suffix`: where it was below the container it moved in; `stops` in reading order.
function landIn(cell, from, suffix, dir, stops, at, here) {
    let to = cell;
    if (suffix.length && suffix[0].c === from && alike(cell, from)) {
        for (const e of suffix) {
            if (kind(to) !== kind(e.c)) break;
            const cs = cells(to);
            if (!cs.length) break;
            to = cs[Math.min(e.i, cs.length - 1)];
        }
    } else {
        for (let guard = 0; guard < 20; guard++) {
            // a part that's a stop itself (weather's now, a message's head): on it first, before what it
            // holds (from below: into it, its last part)
            if (to !== cell && stops.includes(to) && dir !== "up") break;
            if (to === cell && from !== null && stops.includes(cell) && dir !== "up") break;   // (null: going into the stop it's on)
            if (!kind(to)) {
                // a wrapper (a Loader, an Item) that isn't a stop: into the container inside it, if any
                if (stops.includes(to)) break;
                const inner = outermostContainer(to);
                if (!inner) break;
                to = inner;
            }
            // (cells with nothing to land on, an empty list, passed over)
            const cs = cells(to).filter(x => stops.some(st => isInside(st, x))), k = kind(to);
            if (!cs.length) break;
            if (k === "list") to = dir === "up" ? cs[cs.length - 1] : cs[0];
            else if (k === "flow" && dir === "up" && at) {             // from below: its last line's start
                const maxY = Math.max(...cs.map(x => at(x).y));
                to = cs.find(x => at(x).y >= maxY - 4);
            }
            else if (k === "grid") { const cols = columnsOf(to); to = dir === "up" ? cs[Math.floor((cs.length - 1) / cols) * cols] : cs[0] }
            else if (k === "columns" && at && here) {            // the pane level with it sideways
                const x = at(here).x;
                to = cs.slice().sort((a, b) => distX(at, a, x) - distX(at, b, x))[0];
            } else to = cs[0];
        }
    }
    return stops.find(s => isInside(s, to)) || stops.find(s => isInside(s, cell)) || null;
}

// two cells alike: containers of the same kind made from the same component (a Repeater's or a
// ListView's delegate; QML names an object by its type: "CardRow_QMLTYPE_12(0x…)", an inline one
// with properties of its own a type of its own) with as many cells (every plain CardRow is one
// type: the presets over the play buttons aren't alike)
function alike(a, b) {
    return kind(a) !== "" && kind(a) === kind(b) && typeName(a) === typeName(b) && cells(a).length === cells(b).length
}
function typeName(it) { return String(it).replace(/\(0x[0-9a-f]+.*$/, "") }

// the outermost container inside an item (breadth first), or null
function outermostContainer(it) {
    const queue = Array.from(it.children || []);
    while (queue.length) {
        const x = queue.shift();
        if (x.visible === false) continue;
        if (kind(x)) return x;
        for (const ch of Array.from(x.children || [])) queue.push(ch);
    }
    return null;
}

// how far sideways x is from an item's span (0 inside it): at(item) gives its left edge x and width w
function distX(at, item, x) { const p = at(item); return Math.max(0, p.left - x, x - (p.left + p.w)) }

// a key in the structure: the stop it leads to; "out" when it leads out of the outermost container
// (towards the bar, or off the edge: the caller decides); null when the stop isn't in one at all.
// `at(it)`: where an item is on screen: { x, y } its centre, { left, w } its span sideways.
function move(it, dir, stops, root, at) {
    const path = pathOf(it, root);
    if (!path.length) return null;
    // a container that's a stop itself (a message's head, said in full, holding its buttons): onwards
    // goes into it, and back out of its first part comes back to it
    if (kind(it) && along(it, dir) > 0) {
        const into = landIn(it, null, [], dir, stops, at, it);
        if (into && into !== it) return into;
    }
    for (let k = path.length - 1; k >= 0; k--) {
        const e = path[k];
        // the next cell that way with something to land on (a swatch, a label: passed over)
        for (let j = step(e.c, e.i, dir, at); j >= 0; j = step(e.c, j, dir, at)) {
            const cell = cells(e.c)[j];
            let to;
            if (kind(e.c) === "columns" && at) {            // into the pane beside: the stop level with this one
                const y = at(it).y, inPane = stops.filter(s => isInside(s, cell));
                to = inPane.sort((a, b) => Math.abs(at(a).y - y) - Math.abs(at(b).y - y))[0] || null;
            } else {
                to = landIn(cell, e.cell, path.slice(k + 1), dir, stops, at, it);
            }
            if (to) return entered(to, cell, stops, at);
        }
        if (stops.includes(e.c) && along(e.c, dir) < 0) return e.c;
    }
    return "out";
}

// a key along a container's own way through: 1 onwards (↓ in a list, → in a row), -1 back, 0 across it
function along(c, dir) {
    const k = kind(c), vertical = dir === "up" || dir === "down", d = dir === "down" || dir === "right" ? 1 : -1;
    if (k === "list") return vertical ? d : 0;
    if (k === "row" || k === "flow" || k === "columns") return vertical ? 0 : d;
    if (k === "grid") return d;
    return 0;
}

// a container entered from outside that names the cell to enter at (`cardEnter`: a calendar's days,
// not its week numbers beside them, as a grid is entered at its current cell): there, the stop level
// with the one it would have landed on (else its first)
function entered(to, cell, stops, at) {
    const path = pathOf(to, cell);
    const chain = [cell].concat(path.map(e => e.c)).filter((c, i, a) => a.indexOf(c) === i);
    for (const c of chain) {
        const e = c.cardEnter;
        if (!e || e.visible === false || isInside(to, e)) continue;
        const inE = stops.filter(x => isInside(x, e));
        if (!inE.length) continue;
        if (!at) return inE[0];
        const y = at(to).y;
        return inE.reduce((b, x) => Math.abs(at(x).y - y) < Math.abs(at(b).y - y) ? x : b);
    }
    return to;
}

// "3 of 8" for a stop that stands for a list's row (the first stop in its cell): its place in the
// innermost list around it with announcePosition, else null
function position(it, stops, root) {
    const path = pathOf(it, root);
    for (let k = path.length - 1; k >= 0; k--) {
        const e = path[k];
        if (kind(e.c) !== "list" || e.c.announcePosition !== true) continue;
        const first = stops.find(s => isInside(s, e.cell));
        if (first !== it) return null;
        // a ListView makes only the rows in view: its own index and count, not the delegates there are
        const lv = isListView(e.c);
        const n = lv ? e.c.count : cells(e.c).length;
        const i = lv ? e.c.indexAt(e.cell.x + 1, e.cell.y + 1) : e.i;
        return n > 1 && i >= 0 ? { index: i + 1, count: n } : null;
    }
    return null;
}
