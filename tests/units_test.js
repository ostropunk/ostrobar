// elements/Units.qml's number(), percent(), size() and mib(): numbers as the bar's language writes
// them (pills each wrote " %", "%", toFixed's "2.4" and "MB" by hand). Read straight from the QML,
// with a Swedish-like and an English-like language stood in for. Run: node tests/units_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "elements/Units.qml"), "utf8");
function fn(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Units.qml`);
    // (up to the next comment, function or the end of the Singleton)
    return src.slice(start, start + src.slice(start + 1).search(/\n    (\/\/|function)|\n\}/) + 1);
}
function language(decimal, words) {
    return {
        locale: { toString: (x, f, d) => x.toFixed(d).replace(".", decimal) },
        t: (key, vars) => (words[key] ?? key).replace(/\{(\w+)\}/g, (m, k) => vars[k])
    };
}
const make = Language => new Function("Language", [fn("number"), fn("percent"), fn("size"), fn("mib"),
    "return { number, percent, size, mib };"].join("\n"))(Language);
const sv = make(language(",", { "bar.percent": "{n} %", "bar.size_b": "{n} B", "bar.size_kb": "{n} kB", "bar.size_mb": "{n} MB", "bar.size_mib": "{n} MiB", "bar.size_gib": "{n} GiB" }));
const en = make(language(".", { "bar.percent": "{n}%", "bar.size_mb": "{n} MB", "bar.size_gib": "{n} GiB" }));
const fr = make(language(",", { "bar.percent": "{n} %", "bar.size_mb": "{n} Mo", "bar.size_gib": "{n} Gio" }));

let bad = 0;
function check(name, got, want) { const ok = got === want; console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`)); if (!ok) bad++; }

check("number: the language's decimal mark (sv)", sv.number(2.44, 1), "2,4");
check("number: the language's decimal mark (en)", en.number(2.44, 1), "2.4");
check("number: whole by default", sv.number(54.6), "55");
check("percent: a space where the language writes one (sv)", sv.percent(54.6), "55 %");
check("percent: none where it doesn't (en)", en.percent(54.6), "55%");
check("percent: with a decimal", sv.percent(3.25, 1), "3,3 %");
check("size: bytes", sv.size(820), "820 B");
check("size: kB", sv.size(14 * 1024), "14 kB");
check("size: MB with the decimal mark", sv.size(2.4 * 1048576), "2,4 MB");
check("size: the language's units (fr: Mo)", fr.size(2.4 * 1048576), "2,4 Mo");
check("mib: MiB under a GiB", sv.mib(512), "512 MiB");
check("mib: GiB from 1024 MiB on", en.mib(15.6 * 1024), "15.6 GiB");
check("mib: French Gio", fr.mib(2048), "2,0 Gio");

console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
