// pills/atlas/AtlasPill.qml vectorFor(): one MapLibre plugin a style (each theme its own), the newest two
// kept (a map may still hold the one before), older ones destroyed; each theme switch used to make one
// more, kept while the bar ran. The function as it is in the QML, with stand-ins for what it uses.
//   node tests/atlasplugins_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/atlas/AtlasPill.qml"), "utf8");
const start = src.indexOf("    function vectorFor(");
if (start < 0) throw new Error("no function vectorFor in AtlasPill.qml");
const body = src.slice(start, src.indexOf("\n    }\n", start) + 6);

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }

const destroyed = [], later = [];
const env = { plugins: {}, vectorKeys: [], root: {},
              vectorComp: { createObject: (parent, props) => ({ style: props.style, destroy() { destroyed.push(this.style) } }) },
              Qt: { callLater: f => later.push(f) } };
const vectorFor = new Function("env", `with (env) { ${body}; return vectorFor }`)(env);

const a = vectorFor("/s/a.json");
check("the same style again: the same plugin", vectorFor("/s/a.json") === a);
vectorFor("/s/b.json"); vectorFor("/s/c.json"); vectorFor("/s/d.json");
later.forEach(f => f());
check("older ones destroyed (a, b)", JSON.stringify(destroyed) === JSON.stringify(["file:///s/a.json", "file:///s/b.json"]), destroyed);
check("two kept (c, d)", Object.keys(env.plugins).sort().join() === "vector|/s/c.json,vector|/s/d.json", Object.keys(env.plugins));
check("a style back after it went: made anew", vectorFor("/s/a.json") !== a && env.plugins["vector|/s/a.json"] !== undefined);
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
