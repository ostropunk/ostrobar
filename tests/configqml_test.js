// Tests for elements/Config.qml's edits that change one entry of your config and leave the rest as
// it is (setMembers → withMember), the same cases as configtext_test.py's set_member ones:
//   node tests/configqml_test.js      (exit 1 on a failure)
// The functions are taken out of Config.qml as they are and run here as plain JavaScript.
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "../elements/Config.qml"), "utf8");
const wanted = ["withMembers", "withoutKey", "withMember", "gap", "entriesAt", "withoutEntry", "inline", "withKey", "stringEnd", "valueEnd", "topLevelValue", "withValue"];
let code = "";
for (const name of wanted) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Config.qml`);
    // a one-line function, or to its closing brace at the function's own indent
    const line = src.slice(start, src.indexOf("\n", start));
    const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
        ? start + line.length : src.indexOf("\n    }\n", start) + 6;
    code += src.slice(start, end) + "\n";
}
// (withValue reads Config's olderNames)
const older = /readonly property var olderNames: (\(\{.*\}\))/.exec(src);
if (!older) throw new Error("no olderNames in Config.qml");
code = `const olderNames = ${older[1]};\n` + code;
const fns = new Function(code + `return { ${wanted.join(", ")} };`)();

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
// a config from before the rename
const OLD = `// mine
{
    "themeRules": [
        { "at": "07:00", "theme": "nord" }
    ],
    "themeAuto": true,
    "theme": "nord"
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
    ["not there yet: added at the top", t => fns.withMember(t, "rules", "x", 1), null],
    ["added to a one-line object (a new config)", t => fns.withMember('{ "themeApps": { "kitty": true } }', "themeApps", "gtk", false),
     '{ "themeApps": { "kitty": true, "gtk": false } }'],
    ["nothing to take out", t => fns.withMember(t, "look", "nope", null), CONFIG],
    ["the last entry taken out: the object goes too", t => fns.withMembers(t, "fonts", { bar: null, desktop: null }),
     CONFIG.replace(`    "fonts": { "bar": "Hurmit Nerd Font", "desktop": "Inter" },\n`, "")],
    ["the only key taken out: an empty config", t => fns.withMembers('// mine\n{\n    "units": { "temperature": "celsius" }\n}\n', "units", { temperature: null }),
     '// mine\n{\n}\n'],
    // the older names ("themeRules", "themeAuto") go with any write of the new ones, else deleting the
    // last rule (which takes "rules" out) brought the old ones back
    ["the last rule deleted: the older name goes too", t => fns.withValue(OLD, "rules", null), OLD.replace(`    "themeRules": [
        { "at": "07:00", "theme": "nord" }
    ],
`, "")],
    ["rules written: the older name goes", t => fns.withValue(OLD, "rules", [{ at: "07:00", theme: "nord" }]), null, '"themeRules"'],
    ["rulesAuto off: themeAuto goes", t => fns.withValue(OLD, "rulesAuto", false), null, '"themeAuto"'],
    ["a key with no older name: the rest stays", t => fns.withValue(OLD, "theme", "gruvbox"), OLD.replace('"theme": "nord"\n', '"theme": "gruvbox"\n')],
];
let bad = 0;
for (const [name, change, want, gone] of cases) {
    const got = change(CONFIG);
    let ok;
    if (gone) ok = !got.includes(gone);
    else if (want === null) {
        ok = got.includes('"rules": { "x": 1 },') && got.includes('"radius": 5');
    } else ok = got === want;
    try { JSON.parse(got.replace(/^\s*\/\/.*$/gm, "")) } catch (e) { ok = false; console.log(`not valid: ${e}`) }
    console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
    if (!ok) { bad++; console.log(got) }
}
console.log(`\n${cases.length - bad} of ${cases.length} passed`);
process.exit(bad ? 1 : 0);
