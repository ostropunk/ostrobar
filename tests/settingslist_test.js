// ⚙'s field for a pill setting (pills/settings/SettingsPill.qml fromText()): a list of numbers with a
// typo in it keeps what was set (it saved [null, 2]), as a number field does; words and numbers as they are.
// The function as it is in the QML.
//   node tests/settingslist_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/settings/SettingsPill.qml"), "utf8");
const start = src.indexOf("        function fromText(");
if (start < 0) throw new Error("no function fromText in SettingsPill.qml");
const body = src.slice(start, src.indexOf("\n        }\n", start) + 10);
const make = (kind, fallback) => new Function("env", `with (env) { ${body}; return fromText }`)({ kind, fallback });

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }
const nums = make("list", [5, 10]);
check("numbers: a list of numbers", JSON.stringify(nums("1, 2,3")) === "[1,2,3]", nums("1, 2,3"));
check("a typo among them: nothing saved (undefined)", nums("1, x2") === undefined, nums("1, x2"));
check("empty: an empty list", JSON.stringify(nums("")) === "[]");
check("words: as they are", JSON.stringify(make("list", ["a"])("kitty, nvim")) === '["kitty","nvim"]');
check("a number field: a typo, undefined", make("number", 3)("3x") === undefined && make("number", 3)("4") === 4);
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
