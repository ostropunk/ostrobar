// Tests for elements/Share.qml: places made and read (geo: URIs, RFC 5870, and the links map sites
// and phones share), and that every pill's Share.accept names only types Share.qml lists.
//   node tests/share_test.js      (exit 1 on a failure)
// The functions are taken out of Share.qml as they are and run here as plain JavaScript.
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const src = fs.readFileSync(path.join(root, "elements/Share.qml"), "utf8");
const wanted = ["geo", "place", "check", "osmLink", "plain", "decode"];
let code = "";
for (const name of wanted) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Share.qml`);
    const line = src.slice(start, src.indexOf("\n", start));
    const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
        ? start + line.length : src.indexOf("\n    }\n", start) + 6;
    code += src.slice(start, end) + "\n";
}
const fns = new Function(code + `return { ${wanted.join(", ")} };`)();

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === undefined ? "" : ": " + JSON.stringify(detail)}`);
    if (!ok) bad++;
}
const near = (p, lat, lon) => p && Math.abs(p.lat - lat) < 1e-6 && Math.abs(p.lon - lon) < 1e-6;

// made: a geo: URI with the name as its query
const made = fns.geo(59.33027777, 18.0583, "Stockholm Central");
check("geo(): a geo: URI, six decimals, the name as q", made.type === "geo" && made.data === "geo:59.330278,18.0583?q=Stockholm%20Central"
      && made.label === "Stockholm Central", made);
check("geo() read back", near(fns.place(made.data), 59.330278, 18.0583) && fns.place(made.data).label === "Stockholm Central");

// read: geo: URIs as phones and apps write them
const cases = [
    ["geo:59.33,18.06", 59.33, 18.06],
    ["geo:59.33,18.06,40;u=35", 59.33, 18.06],                       // altitude, uncertainty
    ["geo:59.33,18.06?z=15", 59.33, 18.06],
    ["geo:0,0?q=59.3293,18.0686(Riksdagen)", 59.3293, 18.0686, "Riksdagen"],   // Android's form
    ["https://www.openstreetmap.org/?mlat=59.33&mlon=18.06#map=16/59.33/18.06", 59.33, 18.06],
    ["https://www.openstreetmap.org/#map=15/59.3293/18.0686", 59.3293, 18.0686],
    ["https://www.google.com/maps/@59.3293,18.0686,15z", 59.3293, 18.0686],
    ["https://maps.google.com/?q=59.3293,18.0686", 59.3293, 18.0686],
    ["https://maps.apple.com/?ll=59.3293,18.0686&q=Pin", 59.3293, 18.0686],
    ["https://osmand.net/map?pin=x&lat=59.3293&lon=18.0686", 59.3293, 18.0686],
];
for (const [text, lat, lon, label] of cases) {
    const p = fns.place(text);
    check(`place("${text}")`, near(p, lat, lon) && (label === undefined || p.label === label), p);
}
// not places: nothing made up
for (const text of ["geo:0,0?q=Drottninggatan+1", "geo:91,0", "geo:10,181", "https://maps.app.goo.gl/abc", "hello", "", "javascript:alert(1)"])
    check(`not a place: "${text}"`, fns.place(text) === null, fns.place(text));
// what comes from outside can't do more than be shown
let threw = false, malformed = null;
try { malformed = fns.place("geo:59.33,18.06?q=%E0%A4%A") } catch (e) { threw = true }
check("a malformed %-escape in a name: no error, the place without it", !threw && near(malformed, 59.33, 18.06) && malformed.label === "", malformed);
check("plain(): markup escaped", fns.plain('<img src="http://x/y.png"><a href="x">&') === '&lt;img src="http://x/y.png"&gt;&lt;a href="x"&gt;&amp;');
check("plain(): long text cut", fns.plain("x".repeat(1000)).length === 301);
check("a very long input isn't read past its start", fns.place("geo:1,2?q=" + "a".repeat(100000)) !== null);
check("geo(): a name can't break out of the URI", !/[ <>"&]/.test(fns.geo(1, 2, 'a"&q=x <b>').data.split("?q=")[1]));
check("osmLink", fns.osmLink({ lat: 59.33, lon: 18.06 }) === "https://www.openstreetmap.org/?mlat=59.33&mlon=18.06#map=16/59.33/18.06");

// every Share.accept in the pills and elements names only listed types
const listed = JSON.parse(/readonly property var types: (\[[^\]]*\])/.exec(src)[1]);
const files = [];
(function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p); else if (p.endsWith(".qml")) files.push(p);
} })(path.join(root, "pills"));
files.push(...fs.readdirSync(path.join(root, "elements")).filter(f => f.endsWith(".qml")).map(f => path.join(root, "elements", f)));
for (const f of files) {
    const s = fs.readFileSync(f, "utf8");
    for (const m of s.matchAll(/Share\.accept\(\s*"([^"]+)"\s*,\s*\{\s*types:\s*\[([^\]]*)\]/g)) {
        const types = [...m[2].matchAll(/"([^"]+)"/g)].map(x => x[1]);
        const unknown = types.filter(t => !listed.includes(t));
        check(`${path.relative(root, f)}: ${m[1]} takes listed types`, !unknown.length, unknown);
    }
}

console.log(`\n${bad ? bad + " failed" : "all passed"}`);
process.exit(bad ? 1 : 0);
