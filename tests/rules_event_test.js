// The rules' "event" condition (elements/Rules.qml eventFor): which event a rule holds for, read
// straight from the QML. Run: node tests/rules_event_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "elements/Rules.qml"), "utf8");
const start = src.indexOf("    function eventFor(");
if (start < 0) throw new Error("no function eventFor in Rules.qml");
const code = src.slice(start, src.indexOf("\n    }\n", start) + 6);
const eventFor = new Function("eventsToday", code + "return eventFor;");

let bad = 0;
function check(what, ok, got) { console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : ": " + JSON.stringify(got)}`); if (!ok) bad++ }

const h = n => n * 3600000;
const events = [
    { title: "Team meeting", calendar: "Work", start: h(9), end: h(10), allDay: false },
    { title: "Lunch", calendar: "Personal", start: h(12), end: h(13), allDay: false },
    { title: "Long workshop", calendar: "Work", start: h(9), end: h(12), allDay: false },
    { title: "Holiday", calendar: "Holidays", start: h(0), end: h(24), allDay: true },
];
const f = eventFor(events);
const title = e => e ? e.title : null;
check("true: an event with a time", title(f({ event: true }, h(12.5))) === "Lunch", title(f({ event: true }, h(12.5))));
check("true: never an all-day one", f({ event: true }, h(20)) === null, f({ event: true }, h(20)));
check("true: the one ending last", title(f({ event: true }, h(9.5))) === "Long workshop", title(f({ event: true }, h(9.5))));
check("a word in the title, any case", title(f({ event: "MEETING" }, h(9.5))) === "Team meeting", title(f({ event: "MEETING" }, h(9.5))));
check("a word: not before it starts", f({ event: "meeting" }, h(8.99)) === null);
check("a word: not at its end", f({ event: "meeting" }, h(10)) === null);
check("a calendar's name", title(f({ event: "work" }, h(11))) === "Long workshop", title(f({ event: "work" }, h(11))));
check("a list", title(f({ event: ["standup", "lunch"] }, h(12.2))) === "Lunch");
check("words: an all-day one counts", title(f({ event: "holiday" }, h(20))) === "Holiday");
check("no match", f({ event: "dentist" }, h(9.5)) === null);
check("false or none: no event", f({ event: false }, h(9.5)) === null && f({}, h(9.5)) === null);
check("no events known", eventFor([])({ event: true }, h(9.5)) === null);

console.log(bad ? `${bad} failed` : "rules_event: ok");
process.exit(bad ? 1 : 0);
