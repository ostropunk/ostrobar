// Tests for elements/ConfigText.js: config.json read with its comments, and changed one value at a time
// with the rest left as it is, the same cases as configtext_test.py's (elements/scripts/configtext.py);
// and that elements/PillFiles.qml parses a pill's file once per change.
//   node tests/configtext_test.js      (exit 1 on a failure)
const fs = require("fs");
const path = require("path");

const file = f => fs.readFileSync(path.join(__dirname, "../elements", f), "utf8");
const fns = new Function(file("ConfigText.js").replace(".pragma library", "")
    + "return { withMember, withMembers, withValue, withPill, read };")();

const CONFIG = `// mine
{
    "look": {
        // corners
        "radius": 5,
        "boxGap": 4
    },
    "fonts": { "bar": "Hurmit Nerd Font", "desktop": "Inter" },
    "themeApps": {
        "kitty": true, "zen": false,
        "mpv": true
    }
}
`;
const cases = [
    ["a size changed", t => fns.withMember(t, "look", "radius", 8), CONFIG.replace('"radius": 5', '"radius": 8')],
    ["a size added", t => fns.withMember(t, "look", "opacity", 90), CONFIG.replace('"boxGap": 4', '"boxGap": 4, "opacity": 90')],
    ["a size taken out, its comment with it", t => fns.withMember(t, "look", "radius", null),
     CONFIG.replace(`        // corners
        "radius": 5,
`, "")],
    ["the last size taken out", t => fns.withMember(t, "look", "boxGap", null), CONFIG.replace(`"radius": 5,
        "boxGap": 4`, '"radius": 5')],
    ["a font taken out, inline", t => fns.withMember(t, "fonts", "bar", null), CONFIG.replace('"bar": "Hurmit Nerd Font", ', "")],
    ["the last font taken out, inline", t => fns.withMember(t, "fonts", "desktop", null), CONFIG.replace(', "desktop": "Inter"', "")],
    ["an app taken out, mid-line", t => fns.withMember(t, "themeApps", "zen", null), CONFIG.replace('"kitty": true, "zen": false,', '"kitty": true,')],
    ["not there yet: added at the top", t => fns.withMember(t, "automations", "x", 1), null],
    ["added to a one-line object (a new config)", t => fns.withMember('{ "themeApps": { "kitty": true } }', "themeApps", "gtk", false),
     '{ "themeApps": { "kitty": true, "gtk": false } }'],
    ["nothing to take out", t => fns.withMember(t, "look", "nope", null), CONFIG],
    ["the last entry taken out: the object goes too", t => fns.withMembers(t, "fonts", { bar: null, desktop: null }),
     CONFIG.replace(`    "fonts": { "bar": "Hurmit Nerd Font", "desktop": "Inter" },\n`, "")],
    ["the only key taken out: an empty config", t => fns.withMembers('// mine\n{\n    "units": { "temperature": "celsius" }\n}\n', "units", { temperature: null }),
     '// mine\n{\n}\n'],
    ["a value changed: the rest stays", t => fns.withValue(t, "look", { radius: 8 }), null, '"radius": 5'],
];
let bad = 0;
for (const [name, change, want, gone] of cases) {
    const got = change(CONFIG);
    let ok;
    if (gone) ok = !got.includes(gone);
    else if (want === null) {
        ok = got.includes('"automations": { "x": 1 },') && got.includes('"radius": 5');
    } else ok = got === want;
    try { JSON.parse(got.replace(/^\s*\/\/.*$/gm, "")) } catch (e) { ok = false; console.log(`not valid: ${e}`) }
    console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
    if (!ok) { bad++; console.log(got) }
}

// ── the rest, one value against another ──
let more = 0;
function is(name, got, want) {
    more++;
    const ok = JSON.stringify(got) === JSON.stringify(want);
    console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
    if (!ok) { bad++; console.log(`  got  ${JSON.stringify(got)}\n  want ${JSON.stringify(want)}`) }
}
const DEFAULTS = '// shipped\n{ "bar": { "right": ["clock", "weather"] } } // "bar"\n';
const BAR = `{
    // "weather" in a comment stays
    "bar": { "left": ["weather", { "box": [{ "clock": { "a": 1, "b": 2 } }, "sound"] }] },
    "monitors": { "DP-1": { "right": ["clock"] } },
    "services": ["weather"]
}
`;
const pill = (src, type, settings) => fns.withPill(src, DEFAULTS, type, settings);
is("a pill gets settings, wherever it's named", pill(BAR, "weather", { x: "y" }),
   BAR.replace('"left": ["weather"', '"left": [{ "weather": { "x": "y" } }').replace('"services": ["weather"]', '"services": [{ "weather": { "x": "y" } }]'));
is("merged with those it has; on another monitor too", pill(BAR, "clock", { b: 3 }),
   BAR.replace('{ "a": 1, "b": 2 }', '{ "a": 1, "b": 3 }').replace('"right": ["clock"]', '"right": [{ "clock": { "b": 3 } }]'));
is("a pill left with none is its name again", pill(BAR, "clock", { a: null, b: null }), BAR.replace('{ "clock": { "a": 1, "b": 2 } }', '"clock"'));
is("no rows of your own: the defaults' first", pill("{\n}\n", "clock", { a: 1 }),
   '{\n    "bar": { "right": [{ "clock": { "a": 1 } }, "weather"] }\n}\n');
is("a pill that isn't on the bar", pill(BAR, "mail", { a: 1 }), null);

is("read: comments and trailing commas", fns.read('// a\n{ "u": "http://x", // b\n "l": [1, 2,], }').value, { u: "http://x", l: [1, 2] });
is("read: a missing comma is on the line it's missing from", fns.read('{\n  "a": 1\n\n  "b": 2\n}').error, { line: 2, comma: true });
is("read: another mistake, on its line", fns.read('{\n  "a": 1,\n  "b": nope\n}').error.line, 3);

// PillFiles.config, taken out of the file as it is
const qml = file("PillFiles.qml"), at = qml.indexOf("    function config(type) {");
let text = '{ "settings": { "a": 1 } }', parses = 0;
const config = new Function("configText", "parsed", "Config", "configPath",
    qml.slice(at, qml.indexOf("\n    }\n", at) + 6) + "return config;")(
    () => text, {}, { parse: t => { parses++; return JSON.parse(t) } }, t => t);
config("x"); config("x");
is("a pill's file is parsed once however often it's asked for", [config("x").settings.a, parses], [1, 1]);
text = '{ "settings": { "a": 2 } }';
is("and again when it changes", [config("x").settings.a, parses], [2, 2]);
text = "";
is("gone: nothing in it", config("x"), {});

console.log(`\n${cases.length + more - bad} of ${cases.length + more} passed`);
process.exit(bad ? 1 : 0);
