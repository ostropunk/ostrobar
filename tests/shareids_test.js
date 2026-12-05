// Tests for elements/Share.qml's ids, receipts and questions, and for how pills use them:
//  1. ids: the sender's name and a hash of its key (the same key, the same id; the key unreadable);
//     a pill takes back only its own
//  2. send / state / withdraw against fake receivers: a receipt { to, id, ok, info }; "can't say" is undefined
//  3. ask: every pill that answers gets the question; answers come as they come; a late one (after
//     the wait, or after the question was asked anew) is dropped; the same question again is the cache
//  4. in the pills: none names another pill's receiver, none calls a hook (only elements/ do), none
//     reads Share.state as true/false (undefined, "can't say", is never "gone")
//   node tests/shareids_test.js      (exit 1 on a failure)
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const src = fs.readFileSync(path.join(root, "elements/Share.qml"), "utf8");
const wanted = ["hash", "validFrom", "newId", "idOf", "own", "remember", "targets", "send", "state", "withdraw", "ask", "answers", "waiting"];
let code = "";
for (const name of wanted) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Share.qml`);
    const line = src.slice(start, src.indexOf("\n", start));
    const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
        ? start + line.length : src.indexOf("\n    }\n", start) + 6;
    code += src.slice(start, end) + "\n";
}
const timers = [];
const env = `
let receivers = {}, changes = 0, asked = {};
const lastUsed = { items: {} };
const askKeep = 15 * 60000, askWait = 30000, questions = ["leave-by"];
const root = null;
const askTimer = { createObject: (p, o) => { const t = { reply: o.reply, start() {} }; timers.push(t); return t } };
const later = [];
const Qt = { callLater: f => later.push(f) };
const console = { warn: () => {} };
`;
const S = new Function("timers", env + code + `return { ${wanted.join(", ")},
    set receivers(r) { receivers = r }, get asked() { return asked }, run() { while (later.length) later.shift()() } };`)(timers);

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === undefined ? "" : ": " + JSON.stringify(detail)}`);
    if (!ok) bad++;
}

// 1. ids
const a = S.idOf("departures", "13|Odenplan|1733400000000"), b = S.idOf("departures", "13|Odenplan|1733400000000");
check("idOf: the same key gives the same id", a === b && a.startsWith("departures:"), a);
check("idOf: another key, another id", S.idOf("departures", "14|Odenplan|1733400000000") !== a);
check("idOf: the key can't be read in it", !a.includes("Odenplan") && !a.includes("13|"), a);
check("idOf: no key, or a bad name: no id", S.idOf("departures", "") === "" && S.idOf("Bad Name", "x") === "");
check("newId: a new one each time, with the name", S.newId("phone") !== S.newId("phone") && S.newId("phone").startsWith("phone:"));
check("newId: no name: outside", S.newId(undefined).startsWith("outside:"));
check("own: only the sender's own", S.own(a, "departures") && !S.own(a, "calendar") && !S.own("departuresx:1", "departures"));

// 2. send / state / withdraw
const made = {}, gone = [];
S.receivers = {
    "clock.alarm": { types: ["text/calendar"], receive: p => { made[p.id] = (made[p.id] ?? 0) + 1; return "Alarm 07:40" },
                     state: id => made[id] ? "active" : "gone", withdraw: id => { delete made[id]; gone.push(id) } },
    "phone.send": { types: ["text/calendar"], receive: p => null },
    "atlas.show": { types: ["geo"], receive: p => "" }
};
const parcel = { type: "text/calendar", data: "BEGIN:VCALENDAR", label: "Train", from: "departures", key: "13|Odenplan|1733400000000" };
const r1 = S.send(parcel, "clock.alarm"), r2 = S.send(parcel, "clock.alarm");
check("send: a receipt { to, id, ok, info }", r1 && r1.to === "clock.alarm" && r1.id === a && r1.ok === true && r1.info === "Alarm 07:40", r1);
check("send: the same key twice reaches the receiver with the same id (it moves, not adds)", r2.id === r1.id && made[a] === 2);
check("send: refused gives ok false", S.send(parcel, "phone.send").ok === false);
check("send: the wrong type or no such receiver gives null", S.send(parcel, "atlas.show") === null && S.send(parcel, "nobody") === null);
const r3 = S.send({ type: "geo", data: "geo:1,2" }, "atlas.show");
check("send: no name, no key: an outside id", r3.id.startsWith("outside:") && r3.ok && r3.info === "");
check("state: what the receiver says", S.state(r1) === "active");
check("state: a receiver that can't say: undefined", S.state({ to: "atlas.show", id: "x" }) === undefined && S.state({ to: "nobody", id: "x" }) === undefined);
S.withdraw(r1, "calendar");
check("withdraw: not by another pill", gone.length === 0);
S.withdraw(r1, "departures");
check("withdraw: by its sender", gone.length === 1 && S.state(r1) === "gone");
S.withdraw({ to: "clock.alarm", id: "lx3k2" }, "departures");
check("withdraw: a receipt from before the ids (no name in it) still works", gone.includes("lx3k2"));

// 2b. where a pill sent a type last comes first; built-in last; Copy isn't remembered
S.receivers = {
    "bar.clipboard": { types: ["text/calendar"], builtIn: true, label: "Copy", receive: p => "" },
    "calendar.add": { types: ["text/calendar"], label: "Calendar", receive: p => "" },
    "clock.alarm": { types: ["text/calendar"], label: "Alarm", receive: p => "" }
};
const order = from => S.targets("text/calendar", "", from).map(t => t.id).join(",");
check("targets: built-in last", order() === "calendar.add,clock.alarm,bar.clipboard", order());
S.send(Object.assign({}, parcel, { from: "calendar" }), "clock.alarm");
check("targets: where the pill sent it last comes first", order("calendar") === "clock.alarm,calendar.add,bar.clipboard", order("calendar"));
check("targets: another pill's last use doesn't count", order("departures") === "calendar.add,clock.alarm,bar.clipboard", order("departures"));
S.send(Object.assign({}, parcel, { from: "calendar" }), "bar.clipboard");
check("targets: a built-in (Copy) isn't remembered as the place it goes", order("calendar").startsWith("clock.alarm"), order("calendar"));

// 3. ask
const replies = {};
S.receivers = {
    "atlas.show": { types: ["geo"], answers: { "leave-by": (q, reply) => { replies.atlas = reply } } },
    "departures.trip": { types: ["geo"], answers: { "leave-by": (q, reply) => { replies.dep = reply } } },
    "phone.send": { types: ["geo"] }
};
const q = { to: "geo:59.3,18.0", arrive: Date.now() + 3600000, modes: ["transit"] };
const k = S.ask("leave-by", q);
S.run();
check("ask: every pill that answers is asked", typeof replies.atlas === "function" && typeof replies.dep === "function");
check("ask: waiting until they answer", S.waiting(k) === true && S.answers(k).length === 0);
replies.atlas([{ mode: "transit", leave: 1, duration: 60, label: "" }]);
check("ask: an answer shows as it comes", S.answers(k).length === 1 && S.answers(k)[0].by === "atlas.show" && S.waiting(k) === true);
replies.dep(null);
check("ask: null is no answer; then nobody's waiting", S.answers(k).length === 1 && S.waiting(k) === false);
check("ask: the same question again is the kept one (nobody asked again)", S.ask("leave-by", q) === k && timers.length === 2);
const q2 = Object.assign({}, q, { modes: ["walk"] });
const k2 = S.ask("leave-by", q2);
S.run();
for (const t of timers.slice(-2)) t.reply(null);     // the wait ran out for both
replies.atlas([{ mode: "walk", leave: 2, duration: 60, label: "" }]);
check("ask: an answer after the wait is dropped", S.answers(k2).length === 0 && S.waiting(k2) === false, S.answers(k2));
// asked anew while an answer is out: the old reply is dropped
const q3 = Object.assign({}, q, { arrive: q.arrive + 1 });
const k3 = S.ask("leave-by", q3);
S.run();
const oldReply = replies.atlas;
S.asked[k3].at = 0;                                 // (kept too long: asked anew next time)
S.asked[k3].waiting = [];
S.ask("leave-by", q3);
S.run();
oldReply([{ mode: "transit", leave: 3, duration: 60, label: "" }]);
check("ask: an answer to the question before it was asked anew is dropped", S.answers(k3).length === 0, S.answers(k3));
check("ask: an unknown question isn't asked", S.ask("nonsense", {}) === "");

// 4. in the pills
const pills = path.join(root, "pills");
const ids = {};          // receiver id → pill
const files = [];
for (const d of fs.readdirSync(pills)) {
    const dir = path.join(pills, d);
    if (!fs.statSync(dir).isDirectory()) continue;
    for (const f of fs.readdirSync(dir).filter(f => f.endsWith(".qml"))) {
        const text = fs.readFileSync(path.join(dir, f), "utf8");
        files.push([d, f, text]);
        for (const m of text.matchAll(/Share\.accept\("([^"]+)"/g)) ids[m[1]] = d;
    }
}
for (const [d, f, text] of files) {
    const code = text.split("\n").filter(l => !/^\s*\/\//.test(l)).join("\n");
    for (const id of Object.keys(ids)) {
        if (ids[id] === d) continue;
        if (code.includes(`"${id}"`)) check(`pills/${d}/${f}: names ${ids[id]}'s receiver "${id}" (send to whoever takes the type, or ask)`, false);
    }
    // (a parcel's or a SendTo's from; one with a `to:` beside it is a time span, the rules' { from: "sunset", to: … })
    for (const line of code.split("\n").filter(l => !/\bto:/.test(l)))
        for (const m of line.matchAll(/\bfrom:\s*"([^"]+)"/g)) if (m[1] !== d) check(`pills/${d}/${f}: sends as "${m[1]}" (a pill's from is its own name)`, false);
    if (/Hooks\.(call|has)\(/.test(code)) check(`pills/${d}/${f}: calls a hook (pills reach each other through Share)`, false);
    for (const m of code.matchAll(/Hooks\.provide\("([^"]+)"/g))
        if (!["notifs.setDnd", "weather.condition"].includes(m[1])) check(`pills/${d}/${f}: offers a new hook "${m[1]}" (Share instead)`, false);
    if (/!\s*Share\.state\(|Share\.state\([^)]*\)\s*(===|!==)\s*(true|false|undefined)\b|Share\.has\(/.test(code))
        check(`pills/${d}/${f}: reads Share.state as yes/no (undefined is "can't say", not "gone")`, false);
}
check("pills: the receivers found", Object.keys(ids).length >= 6, Object.keys(ids));

console.log(bad ? `${bad} failed` : "shareids: ok");
process.exit(bad ? 1 : 0);
