// Tests for pills/calendar/Agenda.qml's "events" question (eventsBetween → nextAsk → answerAsks): a
// question asked while a run reads other days waits for its own run, and isn't answered with the
// first one's days; questions asked together are read in one run.
//   node tests/calendarasks_test.js      (exit 1 on a failure)
// The functions are taken out of Agenda.qml as they are and run against a stand-in for agenda.py.
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "..", "pills/calendar/Agenda.qml"), "utf8");
function fn(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Agenda.qml`);
    const end = src.indexOf("\n    }\n", start);
    const line = src.indexOf("\n", start);
    // a one-line function ends on its own line
    return src.slice(start, src.slice(start, line).trim().endsWith("}") ? line + 1 : end + 6);
}
const names = ["key", "addDays", "eventsBetween", "askDays", "askSplit", "nextAsk", "answerAsks"];

const DAY = 86400000;
const t0 = new Date(2026, 11, 14).getTime();        // a Monday, local midnight
const events = [                                     // what the calendar holds
    { title: "Standup", start: t0 + 9 * 3600000, end: t0 + 10 * 3600000 },
    { title: "Dentist", start: t0 + 7 * DAY + 14 * 3600000, end: t0 + 7 * DAY + 15 * 3600000 },
];

function world() {
    const runs = [];
    const env = {
        eventAsks: [], askRead: null,
        Language: { pad: n => String(n).padStart(2, "0") },
        Quickshell: { shellPath: p => p },
        askProc: { running: false, command: [] },
    };
    const make = new Function("env", `with (env) { ${names.map(fn).join("\n")} return { ${names.join(", ")} }; }`);
    const f = make(env);
    Object.assign(env, f);
    env.askProc = new Proxy({ running: false, command: [] }, {
        set(o, k, v) { o[k] = v; if (k === "running" && v) runs.push(o.command.slice(-4)); return true },
    });
    // agenda.py finishing: the events of the days it read (both dates inclusive), then the exit
    function finish() {
        const c = env.askProc.command, from = new Date(c[c.length - 3] + "T00:00").getTime();
        const to = new Date(c[c.length - 1] + "T00:00").getTime() + DAY;
        env.askProc.running = false;
        f.answerAsks(events.filter(e => e.end > from && e.start < to));
        f.nextAsk();                                    // (onExited, after the stream)
    }
    return { env, f, runs, finish };
}

let bad = 0;
function check(name, ok, extra) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (!ok && extra !== undefined ? `  (${JSON.stringify(extra)})` : "")); if (!ok) bad++; }

// today asked, then next week asked while today's run reads
let w = world(), got = {};
w.f.eventsBetween({ from: t0, to: t0 + DAY }, l => got.today = l);
w.f.eventsBetween({ from: t0 + 7 * DAY, to: t0 + 8 * DAY }, l => got.next = l);
check("one run at a time", w.runs.length === 1, w.runs);
w.finish();
check("today's question: today's event", got.today?.map(e => e.title).join() === "Standup", got.today);
check("next week's isn't answered with today's days", got.next === undefined, got.next);
check("next week's gets a run of its own", w.runs.length === 2 && w.runs[1][1] === "2026-12-21", w.runs);
w.finish();
check("next week's question: next week's event", got.next?.map(e => e.title).join() === "Dentist", got.next);
check("nothing left waiting", w.env.eventAsks.length === 0 && w.env.askRead === null);

// two asked while one reads: one run for both
w = world(); got = {};
w.f.eventsBetween({ from: t0, to: t0 + DAY }, l => got.a = l);
w.f.eventsBetween({ from: t0 + 3 * DAY, to: t0 + 4 * DAY }, l => got.b = l);
w.f.eventsBetween({ from: t0 + 7 * DAY, to: t0 + 8 * DAY }, l => got.c = l);
w.finish();
check("those waiting together are read in one run", w.runs.length === 2 && w.runs[1][1] === "2026-12-17" && w.runs[1][3] === "2026-12-22", w.runs);
w.finish();
check("each gets its own days", got.a?.length === 1 && got.b?.length === 0 && got.c?.map(e => e.title).join() === "Dentist", got);

// questions far apart (over 31 days together): the first one's days first, then the other's
w = world(); got = {};
w.f.eventsBetween({ from: t0 + DAY, to: t0 + 2 * DAY }, l => got.a = l);    // runs at once
w.f.eventsBetween({ from: t0 - 40 * DAY, to: t0 - 39 * DAY }, l => got.far = l);
w.f.eventsBetween({ from: t0 + 7 * DAY, to: t0 + 8 * DAY }, l => got.c = l);
w.finish();
w.finish();
w.finish();
check("far apart: each answered, none with another's days", Array.isArray(got.a) && Array.isArray(got.far) && got.c?.map(e => e.title).join() === "Dentist", got);
check("far apart: no run over 31 days", w.runs.every(r => (new Date(r[3]) - new Date(r[1])) <= 31 * DAY), w.runs);

// a run that prints nothing: its questions get no answer (null), the waiting one still gets its run
w = world(); got = {};
w.f.eventsBetween({ from: t0, to: t0 + DAY }, l => got.a = l);
w.f.eventsBetween({ from: t0 + 7 * DAY, to: t0 + 8 * DAY }, l => got.b = l);
w.env.askProc.running = false;
w.f.answerAsks(null); w.f.nextAsk();
check("a failed run: its question gets null", got.a === null);
check("a failed run: the waiting one gets a run", w.runs.length === 2);
process.exit(bad ? 1 : 0);
