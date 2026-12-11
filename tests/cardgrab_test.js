// elements/CardGrab.qml: a card going away (its pill taken off the bar) leaves every list; kept, a later
// alone() called unpin() on what was gone. CardGrab's functions as they are in the QML, on stand-in cards.
//   node tests/cardgrab_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "elements/CardGrab.qml"), "utf8");
const names = [...src.matchAll(/^    function (\w+)\(/gm)].map(m => m[1]);
if (!names.includes("forget")) throw new Error("no function forget in CardGrab.qml");
const bodies = names.map(n => { const s = src.indexOf(`    function ${n}(`); return src.slice(s, src.indexOf("\n    }\n", s) + 6) });
const env = { beside: [], holder: null, pinned: [] };
const fns = new Function("env", `with (env) { ${bodies.join("\n")}; return { ${names.join(", ")} } }`)(env);

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }
function card(name) { return { name, gone: false, regrabs: 0, unpins: 0, handedOff: false,
    regrab() { if (this.gone) throw new Error(name + " is gone"); this.regrabs++ },
    unpin() { if (this.gone) throw new Error(name + " is gone"); this.unpins++ } } }

const a = card("a"), b = card("b"), c = card("c");
fns.setPinned(a, true); fns.setPinned(b, true); fns.setPinned(c, true);
fns.forget(b); b.gone = true;
check("a card gone: out of the pinned ones", !env.pinned.includes(b), env.pinned.map(x => x.name));
let threw = null;
try { fns.alone(a) } catch (e) { threw = e.message }
check("alone() afterwards doesn't reach it", threw === null && c.unpins === 1, threw);

// cards beside one holding the grab: the holder goes → the newest beside takes the grab
Object.assign(env, { beside: [], holder: null, pinned: [] });
const h = card("h"), x = card("x"), y = card("y");
fns.setPinned(h, true); fns.add(x); fns.add(y);
check("(set up: h holds, x and y beside)", env.holder === h && env.beside.length === 2, env);
fns.forget(h); h.gone = true;
check("the holder gone: the newest beside takes the grab", y.regrabs === 1 && env.holder !== h, env.holder?.name);
check("…and it's in no list", !env.pinned.includes(h) && !env.beside.includes(h));
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
