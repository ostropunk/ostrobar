// The automations' "event" and "forecast" conditions (elements/Automations.qml eventFor, forecastFor), and
// how a "from" / "to" is read and written (timeParts, timeSpec), straight from the QML.
// Run: node tests/automations_conditions_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "elements/Automations.qml"), "utf8");
const start = src.indexOf("    function eventFor(");
if (start < 0) throw new Error("no function eventFor in Automations.qml");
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

// "forecast": now, or within "within" hours (1–12, default 3)
const fs2 = src.indexOf("    function forecastFor(");
if (fs2 < 0) throw new Error("no function forecastFor in Automations.qml");
const fcode = src.slice(fs2, src.indexOf("\n    }\n", fs2) + 6);
const forecast = (now, hours) => new Function("weatherNow", "weatherHours", fcode + "return forecastFor;")(now, hours);
const hours = [{ at: h(1), condition: "cloudy" }, { at: h(2), condition: "rain" }, { at: h(6), condition: "snow" }, { at: h(14), condition: "fog" }];
const ff = forecast("clear", hours);
check("forecast: within 3 h by default", ff({}, 0, ["rain"]) === "rain", ff({}, 0, ["rain"]));
check("forecast: not past within", ff({ within: 1 }, 0, ["rain"]) === "", ff({ within: 1 }, 0, ["rain"]));
check("forecast: further with within", ff({ within: 6 }, 0, ["snow"]) === "snow");
check("forecast: within at most 12", ff({ within: 99 }, 0, ["snow"]) === "snow" && ff({ within: 99 }, 0, ["fog"]) === "");
check("forecast: now counts", forecast("rain", [])({}, 0, ["rain"]) === "rain");
check("forecast: none known", forecast("", [])({}, 0, ["rain"]) === "");
check("forecast: a list", ff({}, 0, ["sleet", "cloudy"]) === "cloudy");

// "from" / "to": read (timeParts) and written (timeSpec)
const fn = name => { const i = src.indexOf(`    function ${name}(`); if (i < 0) throw new Error(`no function ${name} in Automations.qml`); return src.slice(i, src.indexOf("\n    }\n", i) + 6) };
const T = new Function(fn("timeParts") + fn("timeSpec") + "return { timeParts, timeSpec };")();
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
for (const [spec, want] of [
    ["07:30", { at: "time", time: "07:30", offset: 0 }], ["7:05", { at: "time", time: "07:05", offset: 0 }],
    ["sunset", { at: "sunset", time: "", offset: 0 }], ["sunrise+01:15", { at: "sunrise", time: "", offset: 75 }],
    ["sunset-00:30", { at: "sunset", time: "", offset: -30 }], ["sunset - 30m", { at: "sunset", time: "", offset: -30 }],
    ["sunrise+1h", { at: "sunrise", time: "", offset: 60 }], ["sunrise+90", { at: "sunrise", time: "", offset: 90 }],
    ["23:30+01:00", { at: "time", time: "00:30", offset: 0 }],
    ["24:00", null], ["07:60", null], ["sunset+00:75", null], ["dusk", null], ["", null], [undefined, null]])
    check(`timeParts ${JSON.stringify(spec)}`, same(T.timeParts(spec), want), T.timeParts(spec));
for (const [parts, want] of [
    [{ at: "time", time: "07:30", offset: 0 }, "07:30"], [{ at: "sunset", time: "", offset: -30 }, "sunset-00:30"],
    [{ at: "sunrise", time: "", offset: 75 }, "sunrise+01:15"], [{ at: "sunset", time: "", offset: 0 }, "sunset"], [null, ""]])
    check(`timeSpec → ${want || "(nothing)"}`, T.timeSpec(parts) === want, T.timeSpec(parts));
check("read and written: the same", ["sunset-00:30", "sunrise+02:05", "18:45", "sunset"].every(x => T.timeSpec(T.timeParts(x)) === x));

console.log(bad ? `${bad} failed` : "automations_conditions: ok");
process.exit(bad ? 1 : 0);
