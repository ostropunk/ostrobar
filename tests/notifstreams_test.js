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

// the pill's default ("streams" in NotificationConfig.json) is today's: one stream for all, at the bell
const conf = fs.readFileSync(path.join(__dirname, "..", "pills/notification/NotificationConfig.json"), "utf8");
const m = /"streams":\s*(\[[^\n]*\])/.exec(conf);
s = m ? lib.parseStreams(JSON.parse(m[1])) : [];
check("the default: one stream for all, at the bell", s.length === 1 && s[0].apps === null && s[0].urgency === null && s[0].where === "bell", m && m[1]);

// every pill's "placeable" names a setting of its own whose default is a list of records with names
for (const dir of fs.readdirSync(path.join(__dirname, "..", "pills"))) {
    const f = path.join(__dirname, "..", "pills", dir, dir[0].toUpperCase() + dir.slice(1) + "Config.json");
    if (!fs.existsSync(f)) continue;
    const text = fs.readFileSync(f, "utf8").replace(/^\s*\/\/.*$/gm, "").replace(/\s\/\/[^"\n]*$/gm, "");
    let c; try { c = JSON.parse(text) } catch (e) { continue }
    for (const k of Object.keys(c.placeable ?? {})) {
        const d = c.settings?.[k];
        check(`${dir}: "placeable" ${k} is a setting, a list of named records`, Array.isArray(d) && d.length > 0 && d.every(r => r && typeof r === "object" && r.name), d);
    }
}

// the same news twice (folded into one): fixed examples
const Html = new Function(fs.readFileSync(path.join(__dirname, "..", "elements/Html.js"), "utf8").replace(".pragma library", "") + "return { text };")();
const news = new Function("Html", ["plainText", "newsKeys", "sameNews"].map(fn).join("\n") + "return { plainText, newsKeys, sameNews };")(Html);
const same = (a, b) => news.sameNews({ summary: news.plainText(a[0]), body: news.plainText(a[1]) }, { summary: news.plainText(b[0]), body: news.plainText(b[1]) });
check("the bar's mail and the phone's Gmail: the same", same(["Anna Berg", "Lunch on Friday?"], ["Gmail: Anna Berg", "Lunch on Friday?\nHi, are you free"]));
check("case, spaces and markup don't matter", same(["anna  berg", "<b>Lunch</b> on friday?"], ["Anna Berg", "Lunch on Friday?"]));
check("another subject: not the same", !same(["Anna Berg", "Lunch on Friday?"], ["Anna Berg", "Dinner on Friday?"]));
check("another sender: not the same", !same(["Anna Berg", "Hi"], ["Bo Ek", "Hi"]));
check("no text: never the same", !same(["Update", ""], ["Update", ""]));
check("a colon that's part of the title still compares whole", same(["Re: plans", "See you"], ["Re: plans", "See you"]));
check("only the first line of the text counts", same(["Bo Ek", "Photos\nfrom the trip"], ["Bo Ek", "Photos\n3 attachments"]));
// a phone's Signal through KDE Connect: the app as the title, the sender in direction marks, earlier messages first
check("the phone's Signal and Signal Desktop: the same", same(["Anna Berg", "See you at 6"], ["Signal", "⁨Anna Berg⁩: Are you coming?\nI'll bring cake\nSee you at 6"]));
check("the phone's Signal, one message: the same", same(["Anna Berg", "See you at 6"], ["Signal", "⁨Anna Berg⁩: See you at 6"]));
check("the phone's Signal from someone else: not the same", !same(["Anna Berg", "See you at 6"], ["Signal", "⁨Bo Ek⁩: See you at 6"]));
check("a mail's last line alone doesn't make it the same", !same(["Anna Berg", "Lunch on Friday?\nBest, Anna"], ["Anna Berg", "Dinner?\nBest, Anna"]));

process.exit(bad ? 1 : 0);
