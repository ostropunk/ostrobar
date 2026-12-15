// Tests for elements/CardNavigation.js, the keyboard's way through cards built from the card layout
// elements (CardList, CardRow, CardColumns, CardGrid), on made-up items:
//   node tests/cardnav_test.js      (exit 1 on a failure)
// - reading order follows the structure (not where things are), a row before the chips in it
// - a list: ↑/↓ row to row, landing on the same place in the next row (the second chip → the
//   second, or the last there is); out at its ends
// - a row: ←/→ along it, out at its ends; ↑/↓ from a chip go through the list around it
// - panes (columns): ↑/↓ stay in a pane, ←/→ cross, landing level with where it was
// - a grid: ↑/↓ keep the column, ←/→ stop at the row's end; hidden cells and Repeaters don't count
// - a scrolling list (a ListView's delegates) in top-to-bottom order
// - a list's position ("3 of 8") only on a row's first stop, and only with announcePosition
// - a stop in no container: null (the bar then goes by where things are)
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "../elements/CardNavigation.js"), "utf8").replace(".pragma library", "");
const N = new Function(src + "return { compare, compareAt, move, position, pathOf, cells, sorted };")();

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== undefined ? ": " + detail : ""}`);
    if (!ok) bad++;
}

// made-up items: { name, kind, children, y, …extra }
function item(name, kind, children, extra) {
    const it = Object.assign({ name, visible: true, children: children || [], y: 0 }, extra || {});
    if (kind) it.cardLayout = kind;
    for (const c of it.children) c.parent = it;
    return it;
}
const stop = (name, y, x, w) => item(name, "", [], { stop: true, y: y || 0, x: x || 0, w: w || 10 });
// where an item is: its own x, y, w, or (a container) its first cell's
const at = it => { let a = it; while (a.children && a.children.length && a.cardLayout) a = a.children[0]; return { x: (a.x || 0) + (a.w || 10) / 2, y: a.y || 0, left: a.x || 0, w: a.w || 10 } };
function stopsIn(root) {   // in the order the bar would sort them
    const out = [];
    const walk = it => { if (it.stop) out.push(it); for (const c of it.children) walk(c) };
    walk(root);
    return out.sort((a, b) => N.compare(a, b, root) ?? 0);
}
const name = r => r === null ? "null" : typeof r === "string" ? r : r.name;

// ── the ⚙ card: a header row, then the themes, each a row: the theme, then its variant chips ──
const theme = (n, chips) => item(n, "row", [stop(n)].concat(chips.map(c => stop(`${n}/${c}`))));
const themes = item("themes", "list", [
    theme("catppuccin", ["latte", "frappe", "macchiato", "mocha"]),
    theme("dracula", []),
    theme("everforest", ["dark", "light"]),
    theme("gruvbox", ["dark", "light"])], { announcePosition: true });
const header = item("header", "row", [stop("setUp"), stop("leaveOut")]);
const card = item("card", "list", [header, themes, stop("allSettings")]);
const s = stopsIn(card);
check("order: the structure's", s.map(x => x.name).join(" ") ===
      "setUp leaveOut catppuccin catppuccin/latte catppuccin/frappe catppuccin/macchiato catppuccin/mocha dracula everforest everforest/dark everforest/light gruvbox gruvbox/dark gruvbox/light allSettings",
      s.map(x => x.name).join(" "));
{   // the bar's sort: each stop's path worked out once, a container's cells too
    let asked = 0;
    const counted = (it) => { const ch = it.children; Object.defineProperty(it, "children", { get() { asked++; return ch } }); for (const c of ch) counted(c); return it };
    const big = counted(item("big", "list", Array.from({ length: 30 }, (_, i) => theme("t" + i, ["a", "b"]))));
    const all = []; const walk = it => { if (it.stop) all.push(it); for (const c of it.children) walk(c) }; walk(big);
    const mixed = all.map((x, i) => all[i * 37 % all.length]), known = new Map();
    asked = 0;
    const got = N.sorted(mixed.map(it => ({ it, path: N.pathOf(it, big, known) })), (a, b) => N.compareAt(a.it, a.path, b.it, b.path) ?? 0).map(e => e.it);
    check("order: the same with the paths worked out before", got.every((x, i) => x === all[i]));
    check("…a container's cells asked for once in a sort", asked <= 31, asked);
}
const by = n => s.find(x => x.name === n);
const go = (from, dir) => name(N.move(by(from), dir, s, card, at));
check("list: ↓ from the header's first button → the first theme", go("setUp", "down") === "catppuccin", go("setUp", "down"));
check("list: ↓ from a theme → the next theme", go("catppuccin", "down") === "dracula");
check("list: ↓ from the second chip → the next row's second", go("everforest/light", "down") === "gruvbox/light", go("everforest/light", "down"));
check("list: ↓ from a chip to a row with fewer → its last", go("catppuccin/mocha", "down") === "dracula", go("catppuccin/mocha", "down"));
check("list: ↓ from the last theme → out of the themes, on to what's after", go("gruvbox", "down") === "allSettings", go("gruvbox", "down"));
check("list: ↑ from the first stop → out", go("setUp", "up") === "out", go("setUp", "up"));
check("list: ↓ from the last stop → out", go("allSettings", "down") === "out");
check("row: → along it", go("everforest", "right") === "everforest/dark");
check("row: → at its end → out (the next in reading order, the bar decides)", go("everforest/light", "right") === "out");
check("row: ← at its start → out", go("dracula", "left") === "out");
check("position: a row's first stop, 3 of 4", JSON.stringify(N.position(by("everforest"), s, card)) === '{"index":3,"count":4}');
check("position: not on a chip in the row", N.position(by("everforest/dark"), s, card) === null);
check("position: not in a list without announcePosition", N.position(by("setUp"), s, card) === null);

// ── panes: a folder list beside a message list ──
const folders = item("folders", "list", [stop("inbox", 10), stop("sent", 40), stop("trash", 70)]);
const messages = item("messages", "list", [stop("m1", 10), stop("m2", 40), stop("m3", 70), stop("m4", 100)]);
const panes = item("panes", "columns", [folders, messages]);
const ps = stopsIn(panes);
const goP = (from, dir) => name(N.move(ps.find(x => x.name === from), dir, ps, panes, at));
check("panes: ↓ stays in the pane", goP("sent", "down") === "trash");
check("panes: ↓ at a pane's end → out (not into the next pane)", goP("trash", "down") === "out", goP("trash", "down"));
check("panes: → crosses, level with it", goP("sent", "right") === "m2", goP("sent", "right"));
check("panes: ← back, the nearest level", goP("m4", "left") === "trash", goP("m4", "left"));
check("panes: → from the last pane → out", goP("m2", "right") === "out");

// ── a grid: 3 columns, a hidden cell and a Repeater left out ──
const rep = item("repeater", "", [], { model: 3, delegate: {}, count: 3 });
const hidden = stop("hidden"); hidden.visible = false;
const grid = item("grid", "grid", [rep, stop("a"), stop("b"), stop("c"), hidden, stop("d"), stop("e"), stop("f"), stop("g")], { columns: 3 });
const gs = stopsIn(grid).filter(x => x.visible);
const goG = (from, dir) => name(N.move(gs.find(x => x.name === from), dir, gs, grid, at));
check("grid: cells without the Repeater and the hidden one", N.cells(grid).map(x => x.name).join("") === "abcdefg");
check("grid: ↓ keeps the column", goG("b", "down") === "e");
check("grid: ↓ to a short last row's missing cell → out", goG("e", "down") === "out", goG("e", "down"));
check("grid: ↓ to the last row", goG("d", "down") === "g");
check("grid: → within the row", goG("a", "right") === "b");
check("grid: → at the row's end → out, not the next row", goG("c", "right") === "out", goG("c", "right"));
check("grid: ↑ from the first row → out", goG("b", "up") === "out");

// ── a scrolling list: a ListView's delegates, in the order they're shown, not created ──
const content = item("content", "", [stop("r3", 60), stop("r1", 0), stop("r2", 30)]);
const lv = item("listview", "list", [content], { contentItem: content, itemAtIndex: () => null });
content.parent = lv;
const ls = stopsIn(lv);
check("ListView: rows top to bottom", ls.map(x => x.name).join(" ") === "r1 r2 r3", ls.map(x => x.name).join(" "));
check("ListView: ↓", name(N.move(ls[0], "down", ls, lv, at)) === "r2");
// only some rows made (the ones in view): the place and count are the ListView's, not the delegates'
const made = item("made", "", [stop("m4", 120), stop("m5", 150)].map(x => Object.assign(x, { x: 0 })));
const lv2 = item("lv2", "list", [made], { contentItem: made, itemAtIndex: () => null, count: 25, announcePosition: true,
                                          indexAt: (x, y) => Math.floor(y / 30) });
made.parent = lv2;
const ms = stopsIn(lv2);
check("ListView: position from its index and count", JSON.stringify(N.position(ms[1], ms, lv2)) === '{"index":6,"count":25}',
      JSON.stringify(N.position(ms[1], ms, lv2)));

// ── cardEnter: a calendar's week numbers and days side by side, entered at the days ──
const wkCol = item("weeks", "", [stop("w1", 0, 0), stop("w2", 30, 0)]);
const dayCol = item("days", "", [stop("d1", 0, 40), stop("d2", 30, 40)]);
const calGrid = item("calgrid", "row", [wkCol, dayCol], { cardEnter: dayCol });
const monthBar = item("monthbar", "row", [stop("prev", -30, 0), stop("today", -30, 40)]);
const leftP = item("leftpane", "list", [monthBar, calGrid]);
const agendaP = item("agendapane", "list", [stop("a1", 0, 300), stop("a2", 30, 300)]);
const calCard = item("calcard", "columns", [leftP, agendaP]);
const cs2 = stopsIn(calCard);
const goK = (from, dir) => name(N.move(cs2.find(x => x.name === from), dir, cs2, calCard, at));
check("cardEnter: ↓ from the month bar → the days, not the week numbers", goK("today", "down") === "d1", goK("today", "down"));
check("cardEnter: ← from the agenda → the days, level with it", goK("a2", "left") === "d2", goK("a2", "left"));
check("cardEnter: → from a week number → the days (inside it, a plain move)", goK("w1", "right") === "d1", goK("w1", "right"));
check("cardEnter: Tab order still the week numbers first", N.compare(cs2.find(x => x.name === "w1"), cs2.find(x => x.name === "d1"), calCard) < 0);

// ── a flow: chips over two lines (x, y), then a footer ──
const fl = item("flow", "flow", [stop("f1", 0, 0), stop("f2", 0, 50), stop("f3", 0, 100), stop("f4", 30, 0), stop("f5", 30, 60)]);
const flCard = item("flcard", "list", [stop("above", -40, 0), fl, stop("below", 80, 0)]);
const fs2 = stopsIn(flCard);
const goF = (from, dir) => name(N.move(fs2.find(x => x.name === from), dir, fs2, flCard, at));
check("flow: → along, onto the next line", goF("f3", "right") === "f4", goF("f3", "right"));
check("flow: ↓ to the line below, nearest sideways", goF("f2", "down") === "f5", goF("f2", "down"));
check("flow: ↓ from the last line → out of it", goF("f5", "down") === "below", goF("f5", "down"));
check("flow: ↑ from the first line → out of it", goF("f2", "up") === "above", goF("f2", "up"));
check("flow: ↑ from below → its last line's start", goF("below", "up") === "f4", goF("below", "up"));

// ── ↑ from below into a list whose last part is empty (no departures): its last part with a stop ──
const emptyList = item("emptylist", "list", []);
const page = item("page", "list", [item("chips", "row", [stop("c1", 0, 0), stop("c2", 0, 30)]), emptyList]);
const pgCard = item("pgcard", "list", [page, stop("credits", 90, 0)]);
const pgs = stopsIn(pgCard);
check("landing: ↑ past an empty list → the part above it", name(N.move(pgs.find(x => x.name === "credits"), "up", pgs, pgCard, at)) === "c1",
      name(N.move(pgs.find(x => x.name === "credits"), "up", pgs, pgCard, at)));

// ── rows that only happen to be rows (tabs over a toolbar: other components) aren't alike ──
const named = (n, k, ch, type) => item(n, k, ch, { toString: () => type + "(0x1)" });
const tabsR = named("tabs", "row", [stop("tA", 0, 0), stop("tB", 0, 30)], "CardRow_QMLTYPE_3");
const toolR = named("tool", "row", [stop("x1", 40, 0), stop("x2", 40, 30), stop("x3", 40, 60)], "QQuickItem_QML_9");
const tCard = item("tcard", "list", [tabsR, toolR]);
const tss = stopsIn(tCard);
check("alike: ↓ from the second tab onto a toolbar → its start, not its second", name(N.move(tss.find(x => x.name === "tB"), "down", tss, tCard, at)) === "x1",
      name(N.move(tss.find(x => x.name === "tB"), "down", tss, tCard, at)));

// ── a container that's a stop itself (a message's head holding its buttons) ──
const headBtns = item("hbtns", "row", [stop("reply", 40, 0), stop("forward", 40, 40)]);
const head = item("head", "list", [item("subject"), headBtns], { stop: true });
const msgPane = item("msgpane", "list", [head, stop("body", 80, 0)]);
const hs = stopsIn(msgPane);
const goH = (from, dir) => name(N.move(hs.find(x => x.name === from), dir, hs, msgPane, at));
check("stop container: ↓ from the head → its buttons", goH("head", "down") === "reply", goH("head", "down"));
check("stop container: ↑ from its buttons → the head", goH("forward", "up") === "head", goH("forward", "up"));
check("stop container: ↓ from its buttons → past it", goH("reply", "down") === "body", goH("reply", "down"));
check("stop container: ↑ from below → its last part", goH("body", "up") === "reply", goH("body", "up"));
check("stop container: ↓ from above lands on it, not inside", name(N.move(hs.find(x => x.name === "head"), "up", hs, msgPane, at)) === "out");
const above = item("above2", "list", [stop("place", -40, 0), item("nowbox", "list", [item("deg"), item("details", "list", [stop("wind", 10, 0), stop("rain", 20, 0)])], { stop: true })]);
const as2 = stopsIn(above);
check("stop container: ↓ into it from above → on it", name(N.move(as2.find(x => x.name === "place"), "down", as2, above, at)) === "nowbox",
      name(N.move(as2.find(x => x.name === "place"), "down", as2, above, at)));
check("stop container: read before what it holds", N.compare(hs.find(x => x.name === "head"), hs.find(x => x.name === "reply"), msgPane) < 0);

// ── the same component, other cell counts (presets over play buttons): not alike ──
const presets = named("presets", "row", ["1", "3", "5", "10"].map((n, i) => stop("p" + n, 0, i * 30)), "CardRow_QMLTYPE_3");
const playBtns = named("play", "row", [stop("reset", 40, 0), stop("play", 40, 30), stop("close", 40, 60)], "CardRow_QMLTYPE_3");
const timerC = item("timer", "list", [presets, playBtns]);
const tms = stopsIn(timerC);
check("alike: ↓ from the third preset onto the buttons → their start", name(N.move(tms.find(x => x.name === "p5"), "down", tms, timerC, at)) === "reset",
      name(N.move(tms.find(x => x.name === "p5"), "down", tms, timerC, at)));

// ── a whole card: rows, panes, a grid, a footer; landing by the way it came ──
const wRows = item("wrows", "list", [theme("alpha", ["1", "2"]), theme("gamma", ["1"])]);
const wPanes = item("wpanes", "columns", [item("left", "list", [stop("L1", 0, 0, 100), stop("L2", 20, 0, 100), stop("L3", 40, 0, 100)]),
                                           item("right", "list", [stop("R1", 0, 200, 100), stop("R2", 20, 200, 100)])]);
const wGrid = item("wgrid", "grid", ["G0", "G1", "G2", "G3", "G4", "G5", "G6"].map(n => stop(n)), { columns: 3 });
const whole = item("whole", "list", [wRows, wPanes, wGrid, stop("footer")]);
const ws = stopsIn(whole);
const goW = (from, dir) => name(N.move(ws.find(x => x.name === from), dir, ws, whole, at));
check("landing: ↓ from a row into panes → the first pane's first, not the same index", goW("gamma", "down") === "L1", goW("gamma", "down"));
check("landing: ↑ from below into a grid → its last row's start", goW("footer", "up") === "G6", goW("footer", "up"));
check("landing: ↑ from the first pane into rows → the last row", goW("L1", "up") === "gamma", goW("L1", "up"));
check("landing: ↓ from the grid… ↑ from the grid's top into panes → the pane level with it", goW("G0", "up") === "L3", goW("G0", "up"));
const gR = ws.find(x => x.name === "G2"); gR.x = 220;
check("landing: ↑ from a cell under the right pane → that pane's last", goW("G2", "up") === "R2", goW("G2", "up"));

// ── the ⚙ card's theme rows as they are: the row's own stop, a swatch and a name (no stops), its chips
// in a row of their own; a one-variant scheme without chips ──
const trow = (n, chips) => item(n + "-row", "row", [stop(n), item(n + "-swatch"), item(n + "-name")]
    .concat(chips.length ? [item(n + "-chips", "row", chips.map(c => stop(`${n}/${c}`)))] : []));
const tl = item("tl", "list", [trow("everforest", ["dark", "light"]), trow("dracula", []), trow("gruvbox", ["dark", "light"])]);
const ts = stopsIn(tl);
const goT = (from, dir) => name(N.move(ts.find(x => x.name === from), dir, ts, tl, at));
check("theme rows: → from the row passes the swatch and name to its first chip", goT("everforest", "right") === "everforest/dark", goT("everforest", "right"));
check("theme rows: → along the chips", goT("everforest/dark", "right") === "everforest/light");
check("theme rows: → past the last chip → out", goT("everforest/light", "right") === "out", goT("everforest/light", "right"));
check("theme rows: ↓ from a chip to a row without chips → that row", goT("everforest/light", "down") === "dracula", goT("everforest/light", "down"));
check("theme rows: ↓ from the second chip over one without → still a row", goT("dracula", "down") === "gruvbox");

// ── the ⚙ card as a whole: a box (a text and its buttons), the themes inside a wrapper (a Loader), a
// last button ──
const box = item("box", "list", [stop("boxText"), item("boxButtons", "row", [stop("setUp2"), stop("leaveOut2")])]);
const loader = item("loader", "", [item("themePage", "list", [item("themes2", "list", [trow("cat", ["a", "b"]), trow("tokyo", ["c"])])])]);
const gear = item("gear", "list", [box, item("spacer"), loader, item("more", "", [stop("allSettings2")])]);
const gs2 = stopsIn(gear);
const goC = (from, dir) => name(N.move(gs2.find(x => x.name === from), dir, gs2, gear, at));
check("⚙: ↑ from the last button into the wrapped themes → the last theme", goC("allSettings2", "up") === "tokyo", goC("allSettings2", "up"));
check("⚙: ↑ from the first theme into the box → its buttons (its last row), not its text", goC("cat", "up") === "setUp2", goC("cat", "up"));
check("⚙: ↓ from the box's buttons → the first theme", goC("leaveOut2", "down") === "cat", goC("leaveOut2", "down"));

// ── not in a container ──
const loose = item("loose", "", [stop("x"), stop("y")]);
const xs = stopsIn(loose);
check("no container: null (by where things are)", N.move(xs[0], "down", xs, loose, at) === null);
check("no container: no order of its own", N.compare(xs[0], xs[1], loose) === null);

console.log(`\n${bad ? bad + " failed" : "all passed"}`);
// sorted: ends and keeps every element even when the comparison isn't consistent (rock, paper,
// scissors: Qt's .sort() is std::sort, which can run for ever on that: the theme editor's Tab, 2026-12-12)
{
    const rps = ["rock", "paper", "scissors"], beats = { rock: "scissors", paper: "rock", scissors: "paper" };
    const list = []; for (let i = 0; i < 300; i++) list.push(rps[(i * 7) % 3]);
    const out = N.sorted(list, (a, b) => a === b ? 0 : beats[a] === b ? -1 : 1);
    check("sorted: an inconsistent comparison still ends, every element kept", out.length === list.length
        && rps.every(x => out.filter(y => y === x).length === list.filter(y => y === x).length));
    const nums = [5, 3, 9, 1, 3, 7, 0, 8];
    check("sorted: a consistent one sorts as .sort() does", N.sorted(nums, (a, b) => a - b).join() === nums.slice().sort((a, b) => a - b).join());
    const pairs = [[1, "a"], [0, "b"], [1, "c"], [0, "d"]];
    check("sorted: stable (equal ones keep their order)", N.sorted(pairs, (a, b) => a[0] - b[0]).map(p => p[1]).join("") === "bdac");
}
process.exit(bad ? 1 : 0);
