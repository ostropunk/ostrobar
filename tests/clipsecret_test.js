// Tests for pills/launcher/Launcher.qml's looksSecret(): which clipboard entries the Clipboard tab
// hides as password-like (generated passwords, keys, tokens) and which it shows (words, addresses,
// paths, e-mails, dates, versions, hashes, numbers):
//   node tests/clipsecret_test.js      (exit 1 on a failure)
// The function is taken out of Launcher.qml as it is and run here as plain JavaScript.
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "../pills/launcher/Launcher.qml"), "utf8");
const start = src.indexOf("    function looksSecret(t) {");
if (start < 0) throw new Error("no function looksSecret in Launcher.qml");
const fn = src.slice(start, src.indexOf("\n    }", start) + 6);
const looksSecret = new Function(`${fn}; return looksSecret;`)();

const hide = ["Tr0ub4dor&3xyz", "aX9!kd83Lm2q", "k7#Pq2vX9mL!", "8fG2kL9pQ3rT", "x7$Mn4@pZ1&w",
    "ghp_abcdefghijklmnopqrstuvwxyz0123456789", "sk-proj-abc123DEF456",
    "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc", "-----BEGIN OPENSSH PRIVATE KEY-----\nabc"];
const show = ["https://example.com/Path?x=1&Y=2", "~/Bilder/Wall-2026.png", "someone@example.com",
    "Hej! Ses kl 18.", "ostrobar", "Kommendören", "Señortime!", "2026-11-26", "123456", "+46701234567",
    "QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1", "git commit -m Fix", "MyVariableName2", "Base64Encoder",
    "0a0445e7-0ddc-44d0-8311-8e898d22d26e", "1ceb7cb", "Python3.14", "v0.1.0-rc2", "AB-123-CD",
    "SE4550000000058398257466"];

let failed = 0;
for (const s of hide) if (!looksSecret(s)) { console.log("should hide:", JSON.stringify(s)); failed++ }
for (const s of show) if (looksSecret(s)) { console.log("should show:", JSON.stringify(s)); failed++ }
console.log(`${hide.length + show.length - failed}/${hide.length + show.length}`);
process.exit(failed ? 1 : 0);
