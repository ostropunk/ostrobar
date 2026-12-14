// elements/DateTime.qml's clock(), duration() and when(): the one way every pill writes a running
// time, a length and "when it came" (music, timer, map, mail, phone, notifications each had their own).
// Read straight from the QML, with the locale stood in for. Run: node tests/datetime_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "elements/DateTime.qml"), "utf8");
function fn(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in DateTime.qml`);
    const line = src.slice(start, src.indexOf("\n", start));
    if (line.trimEnd().endsWith("}")) return line;          // a function on one line
    return src.slice(start, src.indexOf("\n    }\n", start) + 6);
}
// the locale: a pattern written back with the date's parts, enough to see which pattern was chosen
const days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"], months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const pad = n => String(n).padStart(2, "0");
const Language = {
    locale: { toString: (d, f) => f.replace(/yyyy|MMM|MM|ddd|dd|d|HH|mm/g, t => ({ yyyy: d.getFullYear(), MMM: months[d.getMonth()], MM: pad(d.getMonth() + 1),
        ddd: days[d.getDay()], dd: pad(d.getDate()), d: d.getDate(), HH: pad(d.getHours()), mm: pad(d.getMinutes()) })[t]) },
    t: (key, args) => key + " " + JSON.stringify(args)
};
const lib = new Function("Language", [
    "function timeFormat() { return 'HH:mm' }",
    "function time(ms) { return Language.locale.toString(new Date(ms), 'HH:mm') }",
    "function dateFormat() { return 'yyyy-MM-dd' }",
    fn("when"), fn("clock"), fn("duration"),
    "return { when, clock, duration };"].join("\n"))(Language);

let bad = 0;
function check(name, got, want) { const ok = got === want; console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`)); if (!ok) bad++; }

check("clock: under an hour, m:ss", lib.clock(185), "3:05");
check("clock: over an hour, h:mm:ss", lib.clock(3725), "1:02:05");
check("clock: pad (a timer), 03:05", lib.clock(185, true), "03:05");
check("clock: rounds, never below 0", lib.clock(-4), "0:00");
check("duration: minutes", lib.duration(25 * 60), 'bar.duration_min {"minutes":25}');
check("duration: hours and minutes", lib.duration(65 * 60), 'bar.duration_h_min {"hours":1,"minutes":5}');

// the hour on a face: "18" or "6" with "PM" (o.twelve stands in for the clock setting)
const face = new Function("Language", ["function twelveHour(o) { return !!(o && o.twelve) }", fn("hourOnFace"), fn("amPm"),
    fn("hour"), "return { hourOnFace, amPm, hour };"].join("\n"))({ locale: { toString: (d, f) => f === "AP" ? (d.getHours() < 12 ? "AM" : "PM") : "?" } });
check("hourOnFace: 24 h, two digits", face.hourOnFace(7), "07");
check("hourOnFace: 12 h, 18 is 6", face.hourOnFace(18, { twelve: true }), "6");
check("hourOnFace: 12 h, midnight and noon are 12", face.hourOnFace(0, { twelve: true }) + "/" + face.hourOnFace(12, { twelve: true }), "12/12");
check("amPm: AM before noon, PM from it", face.amPm(11, { twelve: true }) + "/" + face.amPm(12, { twelve: true }), "AM/PM");
check("amPm: none on 24 h", face.amPm(18), "");
const h20 = new Date(2026, 0, 1, 20).getTime(), h0 = new Date(2026, 0, 1, 0).getTime();
check("hour: 12 h without its AM/PM is 8, not 20", face.hour(h20, { twelve: true }), "8");
check("hour: 12 h with it", face.hour(h20, { twelve: true }, true) + " " + face.hour(h0, { twelve: true }, true), "8PM 12AM");
check("hour: 24 h", face.hour(h20), "20");

const now = new Date(), at = (days, h, m) => { const d = new Date(now); d.setDate(d.getDate() - days); d.setHours(h, m, 0, 0); return d };
const today = at(0, 0, 1);
check("when: today, its time", lib.when(today.getTime()), "00:01");
const tue = at(3, 14, 5);
check("when: this past week, day and time", lib.when(tue.getTime()), `${days[tue.getDay()]} 14:05`);
const old = new Date(now.getFullYear() - 1, 10, 3, 14, 5);
check("when: another year, the date", lib.when(old.getTime()), `${now.getFullYear() - 1}-11-03`);
check("when long: another year, date and time", lib.when(old.getTime(), undefined, true), `3 Nov ${now.getFullYear() - 1} 14:05`);
check("when long: this past week, day of month and time (no weekday)", lib.when(tue.getTime(), undefined, true),
      tue.getFullYear() === now.getFullYear() ? `${tue.getDate()} ${months[tue.getMonth()]} 14:05` : `${tue.getDate()} ${months[tue.getMonth()]} ${tue.getFullYear()} 14:05`);
check("when: nothing, nothing", lib.when(0), "");

console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
