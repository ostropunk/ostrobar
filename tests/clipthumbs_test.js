// The launcher's clipboard thumbnails (pills/launcher/Launcher.qml, its `thumbs` script): the newest
// pictures' thumbnails made once and kept, any other file in the folder removed (a picture deleted from
// the history stayed until logout), and nothing at all done in a folder not ending in /ostrobar/clips.
// The script as it is in the QML, against a stand-in cliphist, in a scratch folder.
//   node tests/clipthumbs_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path"), os = require("os"), cp = require("child_process");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/launcher/Launcher.qml"), "utf8");
const at = src.indexOf("thumbs.command = [");
const m = /\["sh", "-c", ((?:'[^']*'\s*\+?\s*)+),/.exec(src.slice(at));
if (at < 0 || !m) throw new Error("no thumbs script in Launcher.qml");
const script = [...m[1].matchAll(/'([^']*)'/g)].map(x => x[1]).join("");

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "clipthumbs-"));
const bin = path.join(tmp, "bin"), dir = path.join(tmp, "ostrobar", "clips");
fs.mkdirSync(bin); fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(bin, "cliphist"), '#!/bin/sh\necho "picture $2"\n', { mode: 0o755 });
fs.writeFileSync(path.join(dir, "5.png"), "made before");
fs.writeFileSync(path.join(dir, "99.png"), "deleted from the history");
const run = (d, args) => cp.execFileSync("sh", ["-c", script, "sh", d, ...args], { env: { ...process.env, PATH: `${bin}:/usr/bin:/bin` } }).toString();
run(dir, ["5", `${dir}/5.png`, "7", `${dir}/7.png`]);
const files = fs.readdirSync(dir).sort();
check("the wanted ones there, the other gone", JSON.stringify(files) === JSON.stringify(["5.png", "7.png"]), files);
check("one made before kept as it was (not decoded again)", fs.readFileSync(path.join(dir, "5.png"), "utf8") === "made before");
run(dir, []);
check("no pictures left in the history: the folder emptied", fs.readdirSync(dir).length === 0, fs.readdirSync(dir));
const other = path.join(tmp, "elsewhere");
fs.mkdirSync(other); fs.writeFileSync(path.join(other, "keep.png"), "x");
let code = 0;
try { run(other, []) } catch (e) { code = e.status }
check("another folder: refused, nothing removed", code === 1 && fs.existsSync(path.join(other, "keep.png")), code);
fs.rmSync(tmp, { recursive: true });
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
