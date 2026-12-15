// Tests for elements/RowBoxes.qml's sync(), as it is in the file, on a stand-in ListModel: whatever the row
// changes into, the boxes end up as it says, a box whose spec is the same is kept (never made anew), and
// nothing but add, remove and move is used: a ConfigBox makes its pills once, so a spec put into a box
// that stays would show the old ones.
//   node tests/rowboxes_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path");
const qml = fs.readFileSync(path.join(__dirname, "../elements/RowBoxes.qml"), "utf8");
const at = qml.indexOf("    function sync() {");
if (at < 0) throw new Error("no sync() in RowBoxes.qml");
const body = qml.slice(at, qml.indexOf("\n    }\n", at) + 6);

let made = 0;
const row = { rows: [], get count() { return this.rows.length }, get(i) { return this.rows[i] },
    insert(i, r) { if (i > this.rows.length) throw new Error("insert past the end"); this.rows.splice(i, 0, Object.assign({ id: ++made }, r)) },
    remove(i) { this.rows.splice(i, 1) },
    move(a, b, n) { if (n !== 1) throw new Error("moved " + n); this.rows.splice(b, 0, this.rows.splice(a, 1)[0]) } };
const env = { list: row, specs: [], changes: 0, changed() {} };
const sync = new Function("env", `with (env) { ${body}; return sync }`)(env);

let bad = 0;
function check(name, ok, detail) { if (!ok) { bad++; console.log(`FAIL ${name}: ${JSON.stringify(detail)}`) } }
const spec = n => ({ name: n, pills: [{ type: n, props: {} }] });
function to(names) {
    const was = row.rows.map(r => [r.key, r.id]), before = env.changes;
    env.specs = names.map(spec); sync();
    const now = row.rows.map(r => JSON.parse(r.spelled).name);
    check(`→ ${names}: the row is that`, now.join() === names.join(), now);
    for (const [key, id] of was) { const r = row.rows.find(x => x.key === key); if (r) check(`→ ${names}: ${key} kept`, r.id === id, r) }
    check(`→ ${names}: changes counted`, (env.changes > before) === (was.map(w => w[0]).join() !== row.rows.map(r => r.key).join()), env.changes - before);
}
for (const s of ["a b c", "a c", "a x c", "c a x", "c", "", "l l s", "s l", "l s l l", "x"]) to(s.split(" ").filter(x => x));
// and many at random, the same each run
let seed = 7; const rnd = n => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
for (let k = 0; k < 500; k++) to(Array.from({ length: rnd(8) }, () => "abcde"[rnd(5)]));
const n = made; to(row.rows.map(r => JSON.parse(r.spelled).name)); check("the same row again: none made", made === n, made - n);
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
