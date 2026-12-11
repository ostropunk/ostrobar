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

// "repeat": which days (repeatsOn)
const R = new Function("warnOnce", "weekdays", "everies", fn("weekdayOf").replace("function weekdayOf", "const weekdayOf = function") + fn("dateOf") + fn("repeatsOn") + "return { repeatsOn, dateOf };")(
    () => {}, ["mon", "tue", "wed", "thu", "fri", "sat", "sun"], ["day", "week", "month", "year"]);
const D = (y, m, d) => new Date(y, m - 1, d);
for (const [what, rep, day, want] of [
    ["none: every day", undefined, D(2026, 12, 11), true],
    ["week, mon+fri: a Friday", { every: "week", days: ["mon", "fri"] }, D(2026, 12, 11), true],
    ["week, mon+fri: a Saturday", { every: "week", days: ["mon", "fri"] }, D(2026, 12, 12), false],
    ["week, Monday (long name)", { every: "week", days: "Monday" }, D(2026, 12, 14), true],
    ["every other week from a Friday: that one", { every: "week", interval: 2, start: "2026-12-11" }, D(2026, 12, 11), true],
    ["every other week: the next Friday", { every: "week", interval: 2, start: "2026-12-11" }, D(2026, 12, 18), false],
    ["every other week: two weeks on", { every: "week", interval: 2, start: "2026-12-11" }, D(2026, 12, 25), true],
    ["every other day: start", { every: "day", interval: 2, start: "2026-12-01" }, D(2026, 12, 1), true],
    ["every other day: next", { every: "day", interval: 2, start: "2026-12-01" }, D(2026, 12, 2), false],
    ["every other day: over a clock change", { every: "day", interval: 2, start: "2026-03-27" }, D(2026, 3, 31), true],
    ["before start", { every: "day", start: "2026-12-12" }, D(2026, 12, 11), false],
    ["until: the last day counts", { every: "day", until: "2026-12-11" }, D(2026, 12, 11), true],
    ["after until", { every: "day", until: "2026-12-10" }, D(2026, 12, 11), false],
    ["month: start's date", { every: "month", start: "2026-01-11" }, D(2026, 12, 11), true],
    ["month: another date", { every: "month", start: "2026-01-11" }, D(2026, 12, 12), false],
    ["month: days 1 and 15", { every: "month", days: [1, 15] }, D(2026, 12, 15), true],
    ["every 3rd month: not this one", { every: "month", interval: 3, start: "2026-01-11" }, D(2026, 12, 11), false],
    ["every 3rd month: this one", { every: "month", interval: 3, start: "2026-01-11" }, D(2026, 10, 11), true],
    ["year: the day", { every: "year", start: "2020-12-24" }, D(2026, 12, 24), true],
    ["year: not the day", { every: "year", start: "2020-12-24" }, D(2026, 12, 25), false],
    ["not a repeat word", { every: "fortnight" }, D(2026, 12, 11), false],
    ["year between Dec and Feb: December", { every: "year", between: ["12-01", "02-28"] }, D(2026, 12, 11), true],
    ["year between Dec and Feb: January", { every: "year", between: ["12-01", "02-28"] }, D(2027, 1, 20), true],
    ["year between Dec and Feb: the last day", { every: "year", between: ["12-01", "02-28"] }, D(2027, 2, 28), true],
    ["year between Dec and Feb: March", { every: "year", between: ["12-01", "02-28"] }, D(2027, 3, 1), false],
    ["year between Jun and Aug: July", { every: "year", between: ["06-01", "08-31"] }, D(2026, 7, 4), true],
    ["year between Jun and Aug: May", { every: "year", between: ["06-01", "08-31"] }, D(2026, 5, 31), false],
    ["every other winter: this one", { every: "year", interval: 2, start: "2026-12-01", between: ["12-01", "02-28"] }, D(2027, 1, 10), true],
    ["every other winter: the next", { every: "year", interval: 2, start: "2026-12-01", between: ["12-01", "02-28"] }, D(2028, 1, 10), false],
    ["between: not days", { every: "year", between: ["winter"] }, D(2026, 12, 11), false],
    ["not a date", { every: "day", start: "2026-02-30" }, D(2026, 12, 11), false]])
    check(`repeat: ${what}`, R.repeatsOn(rep, day) === want, R.repeatsOn(rep, day));
check("dateOf: a date", R.dateOf("2026-12-11")?.getDate() === 11);
check("dateOf: not one", R.dateOf("2026-13-01") === null && R.dateOf("") === null);

// "temperature" (tempHolds)
const H = new Function("warnOnce", fn("tempHolds") + "return tempHolds;")(() => {});
for (const [t, temp, want] of [
    [{ below: 0 }, -3, true], [{ below: 0 }, 0, false], [{ below: 0 }, 2.5, false],
    [{ above: 25 }, 26, true], [{ above: 25 }, 25, false],
    [{ above: -5, below: 5 }, 0, true], [{ above: -5, below: 5 }, 7, false], [{ above: -5, below: 5 }, -8, false],
    [{ below: 0 }, NaN, false], [{ below: "0" }, -3, false], [3, -3, false], [{}, -3, false]])
    check(`temperature ${JSON.stringify(t)} at ${temp}`, H(t, temp) === want, H(t, temp));

// "app": window classes as case-insensitive patterns, a word or a list
const warned = [];
const A = new Function("warnOnce", fn("appHolds") + "return appHolds;")(t => warned.push(t));
const open = ["steam", "steam_app_1091500", "org.gnome.Nautilus"];
for (const [v, want] of [["steam", true], ["STEAM", true], ["^steam_app_", true], [["nope", "nautilus"], true],
                         ["discord", false], [[], false], ["", false], ["(", false]])
    check(`app ${JSON.stringify(v)}`, A(v, open) === want, A(v, open));
check("app: no windows", A("steam", []) === false);
check("app: a bad pattern is warned about", warned.some(w => w.includes("isn't a pattern")), warned);

// "launch": started once when its time starts, stopped at its end with "close"
const L = new Function(fn("launchFor") + "return launchFor;")();
const r = { launch: "discord", close: true }, c = { index: 0, start: 0 };
const same2 = (a, b) => JSON.stringify(a) === JSON.stringify(b);
check("launch: first look inside its time starts it", same2(L(r, c, undefined, "0@1"), { stop: "", start: true }));
check("launch: first look outside: nothing", same2(L(r, null, undefined, "-"), { stop: "", start: false }));
check("launch: the same start again: nothing (a restart of the bar)", L(r, c, { stamp: "0@1", unit: "u", close: true }, "0@1") === null);
check("launch: its end stops it with close", same2(L(r, null, { stamp: "0@1", unit: "u", close: true }, "-"), { stop: "u", start: false }));
check("launch: its end without close leaves it", same2(L(r, null, { stamp: "0@1", unit: "u", close: false }, "-"), { stop: "", start: false }));
check("launch: a new start (the next day) starts it again", same2(L(r, c, { stamp: "-", unit: "", close: false }, "0@2"), { stop: "", start: true }));
check("launch: an automation gone stops what it started", same2(L(undefined, null, { stamp: "0@1", unit: "u", close: true }, "-"), { stop: "u", start: false }));
check("launch: an empty command starts nothing", same2(L({ launch: " " }, c, undefined, "0@1"), { stop: "", start: false }));

console.log(bad ? `${bad} failed` : "automations_conditions: ok");
process.exit(bad ? 1 : 0);
