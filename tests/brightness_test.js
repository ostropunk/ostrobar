// pills/brightness/Brightness.qml fresher(): a read of the lights that started before a set had landed
// keeps what was set (it gave the old value back: the slider jumped back); any other read is taken as
// it comes. The function as it is in the QML.
//   node tests/brightness_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/brightness/Brightness.qml"), "utf8");
const start = src.indexOf("    function fresher(");
if (start < 0) throw new Error("no function fresher in Brightness.qml");
const fresher = new Function(src.slice(start, src.indexOf("\n    }\n", start) + 6) + "return fresher;")();

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }
const read = { name: "intel_backlight", kind: "backlight", pct: 50, max: 19200 };
const shown = { name: "intel_backlight", kind: "backlight", pct: 70, max: 19200 };

check("a read from before the set: the set value kept", fresher(read, shown, true).pct === 70);
check("…the rest as read", fresher(read, shown, true).max === 19200 && read.pct === 50);
check("a read after it: as read (something else may have changed it)", fresher(read, shown, false).pct === 50);
check("another light: as read", fresher(read, { name: "acpi_video0", pct: 70 }, true).pct === 50);
check("none shown yet (the start): as read", fresher(read, null, true) === read);
check("none read: none", fresher(null, shown, true) === null);
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
