// Which notification stream takes a notification (pills/notification/Notifs.qml parseStreams,
// pickStream, patterns, allowed), read straight from the QML. Run: node tests/notifstreams_test.js
const fs = require("fs"), path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "pills/notification/Notifs.qml"), "utf8");
function fn(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Notifs.qml`);
    const end = src.indexOf("\n    }\n", start);
    const line = src.indexOf("\n", start);
    // a one-line function ends on its own line
    return src.slice(start, src.slice(start, line).trim().endsWith("}") ? line : end + 6);
}
const code = ["patterns", "allowed", "parseStreams", "pickStream"].map(fn).join("\n");
const lib = new Function("console", code + "return { parseStreams, pickStream };")({ warn: () => {} });

let bad = 0;
function check(what, ok, got) { console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : ": " + JSON.stringify(got)}`); if (!ok) bad++ }

const discord = { appName: "Discord", desktopEntry: "discord" };
const mail = { appName: "ostrobar mail", desktopEntry: "" };

let s = lib.parseStreams(undefined);
check("none: one stream at the bell", s.length === 1 && s[0].name === "rest" && s[0].where === "bell", s);
check("none: everything to it", lib.pickStream(s, discord, "normal") === "rest");

s = lib.parseStreams([
    { name: "Chat", apps: ["discord", "twitch"], captured: true, where: { corner: "bottom-left", x: 40, y: 40 } },
    { name: "urgent", urgency: ["critical"], captured: false },
]);
check("a rest stream made when none catches all", s.map(x => x.name).join() === "chat,urgent,rest", s.map(x => x.name));
check("names in lower case", s[0].name === "chat");
check("an app pattern matches", lib.pickStream(s, discord, "critical") === "chat");
check("the first match wins", lib.pickStream(s, discord, "normal") === "chat");
check("urgency matches", lib.pickStream(s, mail, "critical") === "urgent");
check("the rest", lib.pickStream(s, mail, "normal") === "rest");
check("captured kept", s[0].captured === true && s[1].captured === false && s[2].captured === null);
check("where kept; missing = bell", typeof s[0].where === "object" && s[1].where === "bell");

s = lib.parseStreams([{ name: "a", apps: ["x"] }, { name: "all", captured: false }, { name: "never" }]);
check("a stream without apps or urgency catches the rest", lib.pickStream(s, mail, "normal") === "all" && s.length === 3, s.map(x => x.name));
s = lib.parseStreams([{ apps: ["x"] }, { name: "b" }, { name: "B" }, "junk"]);
check("no name, twice the same, not an object: left out", s.map(x => x.name).join() === "b", s.map(x => x.name));

process.exit(bad ? 1 : 0);
