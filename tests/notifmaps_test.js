// pills/notification/Notifs.qml's maps by notification id (arrival times, streams, senders, what was
// folded into what) lose the ids that are gone: they only grew, for as long as the bar ran.
// trimmed(map, live, last), read straight from the QML. Run: node tests/notifmaps_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/notification/Notifs.qml"), "utf8");
const start = src.indexOf("    function trimmed(");
if (start < 0) throw new Error("no function trimmed in Notifs.qml");
const trimmed = new Function(src.slice(start, src.indexOf("\n    }\n", start) + 6) + "return trimmed;")();

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }

const map = { 3: "a", 7: "b", 9: "c", 12: "d" };
let got = trimmed(map, new Set(["7", "9"]), 10);
check("a gone id (3) out, the live ones (7, 9) kept", got && !("3" in got) && got[7] === "b" && got[9] === "c", got);
check("an id newer than the newest seen (12 > 10) kept: its sender came first", got && got[12] === "d", got);
check("the map itself not changed (a copy, for the binding)", map[3] === "a");
check("nothing gone: null (nothing to set)", trimmed({ 7: 1, 9: 2 }, new Set(["7", "9"]), 9) === null);
got = trimmed({ 1: 1, 2: 2 }, new Set(), 5);
check("all gone: empty", got && Object.keys(got).length === 0, got);
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
