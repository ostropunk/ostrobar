// The phone's status (pills/phone/Phone.qml): its shell script against a stand-in busctl, then
// parseStatus(). Each property is read and named on its own: when one fails (here the phone's name)
// the others keep their meaning (they were read by position: "reachable" became the name's line).
//   node tests/phonestatus_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path"), os = require("os"), cp = require("child_process");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/phone/Phone.qml"), "utf8");
const start = src.indexOf("    function parseStatus(");
if (start < 0) throw new Error("no function parseStatus in Phone.qml");
const parseStatus = new Function(src.slice(start, src.indexOf("\n    }\n", start) + 6) + "return parseStatus;")();
const m = /command: \["sh", "-c", `([\s\S]*?)`,/.exec(src.slice(src.indexOf("id: status")));
if (!m) throw new Error("no status script in Phone.qml");

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(detail)}`)); if (!ok) bad++; }

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "phonestatus-"));
// busctl: the name can't be read (fails); the rest answers as KDE Connect does
fs.writeFileSync(path.join(dir, "busctl"), `#!/bin/sh
last=""; for a in "$@"; do last="$a"; done
case "$last" in
  name) exit 1 ;;
  isReachable) echo "b true" ;;
  charge) echo "i 76" ;;
  isCharging) echo "b false" ;;
esac
`, { mode: 0o755 });
const out = cp.execFileSync("sh", ["-c", m[1], "sh", "abc123"], { env: { ...process.env, PATH: `${dir}:/usr/bin:/bin` } }).toString();
fs.rmSync(dir, { recursive: true });
const s = parseStatus(out);
check("the phone's id", s.device === "abc123", s);
check("a name that can't be read: none", s.name === "", s);
check("reachable still reachable", s.reachable === true, s);
check("the battery its own", s.battery === 76 && s.charging === false, s);

const all = parseStatus('dev x\nname s "Pixel 9"\nisReachable b true\ncharge i 40\nisCharging b true\n');
check("all read: name, battery, charging", all.name === "Pixel 9" && all.battery === 40 && all.charging === true, all);
const away = parseStatus('dev x\nname s "Pixel 9"\nisReachable b false\ncharge i 40\n');
check("not reachable: no battery shown", away.reachable === false && away.battery === -1, away);
check("no phone: nothing", parseStatus("").device === "");
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
