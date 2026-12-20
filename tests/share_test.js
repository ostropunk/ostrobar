// Tests for elements/Share.qml: places made and read (geo: URIs, RFC 5870, and the links map sites
// and phones share), and that every pill's Share.accept names only types Share.qml lists.
//   node tests/share_test.js      (exit 1 on a failure)
// The functions are taken out of Share.qml as they are and run here as plain JavaScript.
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const src = fs.readFileSync(path.join(root, "elements/Share.qml"), "utf8");
const wanted = ["geo", "place", "check", "osmLink", "plain", "decode", "event", "readEvent", "gpx", "readGpx", "every",
                "picture", "pictureFiles", "pictureType", "webLink"];
let code = "";
for (const name of wanted) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Share.qml`);
    const line = src.slice(start, src.indexOf("\n", start));
    const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
        ? start + line.length : src.indexOf("\n    }\n", start) + 6;
    code += src.slice(start, end) + "\n";
}
// Language.t("bar.key", { count, … }) with the bar's English (languages/en.json "text"), as Language.qml fills it
const enText = JSON.parse(require("child_process").execFileSync("python3", ["-I", "-c",
    "import json, sys; sys.path.insert(0, sys.argv[1] + '/elements/scripts'); import needs; "
    + "print(json.dumps(needs.loads(open(sys.argv[1] + '/languages/en.json').read())['text']))",
    path.join(__dirname, "..")], { encoding: "utf8" }));          // (comments in it: the bar's reader)
const Language = { t: (key, vars = {}) => {
    let e = enText[key.replace(/^bar\./, "")] ?? key;
    if (typeof e === "object") e = vars.count === 1 ? e.one : e.other;
    return e.replace(/\{(\w+)\}/g, (m, k) => k in vars ? String(vars[k]) : m);
} };
const Html = new Function(fs.readFileSync(path.join(root, "elements/Html.js"), "utf8").replace(".pragma library", "")
                          + "return { escape, unescape, text };")();
// home as elements/Location.qml has it: by that word, whatever it's called
const Location = { called: (name, lat, lon) => lat === 59.4 && lon === 18.2 ? "Home" : name };
const fns = new Function("Language", "Html", "Location", "const maxData = 65536;\n" + code + `return { ${wanted.join(", ")} };`)(Language, Html, Location);

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === undefined ? "" : ": " + JSON.stringify(detail)}`);
    if (!ok) bad++;
}
const near = (p, lat, lon) => p && Math.abs(p.lat - lat) < 1e-6 && Math.abs(p.lon - lon) < 1e-6;

// made: a geo: URI with the name as its query
const made = fns.geo(59.33027777, 18.0583, "Stockholm Central");
check("geo(): a geo: URI, six decimals, the name as q", made.type === "geo" && made.data === "geo:59.330278,18.0583?q=Stockholm%20Central"
      && made.label === "Stockholm Central", made);
check("geo() read back", near(fns.place(made.data), 59.330278, 18.0583) && fns.place(made.data).label === "Stockholm Central");
const home = fns.geo(59.4, 18.2, "Made-up street 1");
check("geo(): home isn't sent on with its address", home.label === "Home" && home.data === "geo:59.4,18.2?q=Home", home);

// read: geo: URIs as phones and apps write them
const cases = [
    ["geo:59.33,18.06", 59.33, 18.06],
    ["geo:59.33,18.06,40;u=35", 59.33, 18.06],                       // altitude, uncertainty
    ["geo:59.33,18.06?z=15", 59.33, 18.06],
    ["geo:0,0?q=59.3293,18.0686(Riksdagen)", 59.3293, 18.0686, "Riksdagen"],   // Android's form
    ["https://www.openstreetmap.org/?mlat=59.33&mlon=18.06#map=16/59.33/18.06", 59.33, 18.06],
    ["https://www.openstreetmap.org/#map=15/59.3293/18.0686", 59.3293, 18.0686],
    ["https://www.google.com/maps/@59.3293,18.0686,15z", 59.3293, 18.0686],
    ["https://maps.google.com/?q=59.3293,18.0686", 59.3293, 18.0686],
    ["https://maps.apple.com/?ll=59.3293,18.0686&q=Pin", 59.3293, 18.0686],
    ["https://osmand.net/map?pin=x&lat=59.3293&lon=18.0686", 59.3293, 18.0686],
];
for (const [text, lat, lon, label] of cases) {
    const p = fns.place(text);
    check(`place("${text}")`, near(p, lat, lon) && (label === undefined || p.label === label), p);
}
// not places: nothing made up
for (const text of ["geo:0,0?q=Drottninggatan+1", "geo:91,0", "geo:10,181", "https://maps.app.goo.gl/abc", "hello", "", "javascript:alert(1)"])
    check(`not a place: "${text}"`, fns.place(text) === null, fns.place(text));
// what comes from outside can't do more than be shown
let threw = false, malformed = null;
try { malformed = fns.place("geo:59.33,18.06?q=%E0%A4%A") } catch (e) { threw = true }
check("a malformed %-escape in a name: no error, the place without it", !threw && near(malformed, 59.33, 18.06) && malformed.label === "", malformed);
check("plain(): markup escaped", fns.plain('<img src="http://x/y.png"><a href="x">&') === '&lt;img src="http://x/y.png"&gt;&lt;a href="x"&gt;&amp;');
check("plain(): long text cut", fns.plain("x".repeat(1000)).length === 301);
check("a very long input isn't read past its start", fns.place("geo:1,2?q=" + "a".repeat(100000)) !== null);
check("geo(): a name can't break out of the URI", !/[ <>"&]/.test(fns.geo(1, 2, 'a"&q=x <b>').data.split("?q=")[1]));
check("osmLink", fns.osmLink({ lat: 59.33, lon: 18.06 }) === "https://www.openstreetmap.org/?mlat=59.33&mlon=18.06#map=16/59.33/18.06");

// events (text/calendar, RFC 5545): made and read back
const t0 = Date.UTC(2026, 11, 4, 7, 30), t1 = Date.UTC(2026, 11, 4, 7, 52);
const title = "🚆 17 Åkeshov, 08:52; with \\ and \n" + "x".repeat(80);
const ev = fns.event({ uid: "ostrobar-dep-abc123", title: title, start: t0, end: t1, alarm: 0 });
const back = fns.readEvent(ev.data);
check("event(): a text/calendar parcel", ev.type === "text/calendar" && ev.data.includes("\r\nBEGIN:VEVENT\r\n") && ev.data.endsWith("END:VCALENDAR\r\n"), ev);
check("event(): lines folded at 60 characters", ev.data.split("\r\n").every(l => Array.from(l).length <= 61));
check("event() read back", back && back.uid === "ostrobar-dep-abc123" && back.start === t0 && back.end === t1 && back.alarm === 0
      && back.title === title && !back.allDay, back);
check("event(): no alarm when none asked", fns.readEvent(fns.event({ uid: "u1", title: "x", start: t0 }).data).alarm === null);
check("event(): an alarm 15 min before", fns.readEvent(fns.event({ uid: "u1", title: "x", start: t0, alarm: 15 }).data).alarm === 15);
const g = fns.readEvent("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:abc@google.com\nDTSTART;TZID=Europe/Stockholm:20261204T083000\n"
    + "DTEND;TZID=Europe/Stockholm:20261204T090000\nSUMMARY:Tandläkare\nBEGIN:VALARM\nTRIGGER;VALUE=DURATION:-P0DT1H30M0S\n"
    + "DESCRIPTION:not the title\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR\n");
check("readEvent(): a TZID time as local, a duration with days", g && g.start === new Date(2026, 11, 4, 8, 30).getTime() && g.alarm === 90
      && g.title === "Tandläkare", g);
const day = fns.readEvent("BEGIN:VEVENT\r\nUID:d1\r\nDTSTART;VALUE=DATE:20261224\r\nSUMMARY:Jul\r\nEND:VEVENT");
check("readEvent(): a date alone is a whole day", day && day.allDay && day.start === new Date(2026, 11, 24).getTime(), day);
for (const no of ["", "hello", "BEGIN:VEVENT\nUID:x\nEND:VEVENT", "BEGIN:VEVENT\nUID:../x\nDTSTART:20261204T073000Z\nEND:VEVENT",
                  "BEGIN:VEVENT\nUID:a/b\nDTSTART:20261204T073000Z\nEND:VEVENT", "BEGIN:VEVENT\nUID:x\nDTSTART:soon\nEND:VEVENT"])
    check(`not an event: ${JSON.stringify(no)}`, fns.readEvent(no) === null, fns.readEvent(no));

// trips (application/gpx+xml, GPX 1.1): made and read back
const trip = { name: "Trip to <Slussen> & back", legs: [
    { walk: true, from: "Home", to: "T-Centralen", start: t0, end: t0 + 300000, shape: [[59.331, 18.06], [59.3312, 18.0601]] },
    { line: "14", mode: "METRO", from: "T-Centralen", to: "Slussen", start: t0 + 360000, end: t1, shape: [[59.3312, 18.0601], [59.325, 18.07], [59.3195, 18.0721]] }] };
const gp = fns.gpx(trip), gb = fns.readGpx(gp.data);
check("gpx(): an application/gpx+xml parcel", gp.type === "application/gpx+xml" && gp.data.includes('<gpx version="1.1"') && gp.label === trip.name, gp);
check("gpx(): a name can't break the XML", !gp.data.includes("<Slussen>") && gp.data.includes("&lt;Slussen&gt; &amp;"));
check("gpx() read back", gb && gb.name === trip.name && gb.legs.length === 2 && gb.legs[0].walk && !gb.legs[1].walk
      && gb.legs[1].line === "14" && gb.legs[1].mode === "METRO" && gb.legs[1].from === "T-Centralen" && gb.legs[1].to === "Slussen"
      && gb.legs[1].start === t0 + 360000 && gb.legs[1].end === t1 && gb.legs[1].shape.length === 3 && gb.legs[1].shape[2][0] === 59.3195, gb);
const other = fns.readGpx('<?xml version="1.0"?><gpx><rte><name>Walk</name><rtept lat="59.1" lon="18.1"/><rtept lat=\'59.2\' lon=\'18.2\'><name>End</name></rtept></rte></gpx>');
check("readGpx(): a route's points (another app's GPX)", other && other.legs.length === 1 && other.legs[0].shape.length === 2 && other.legs[0].to === "End", other);
for (const no of ["", "<gpx></gpx>", '<gpx><trk><trkseg><trkpt lat="200" lon="1"/></trkseg></trk></gpx>', "hello"])
    check(`no trip: ${JSON.stringify(no)}`, fns.readGpx(no) === null, fns.readGpx(no));

// pictures (file: URIs, RFC 8089, one a line): made and read back; anything else read as nothing
const shot = "/home/me/Bilder/Skärmbilder/shot 2026 #1%.png";
const pic = fns.picture(shot);
check("picture(): a file: URI, the name as label", pic.type === "picture" && /^file:\/\/\/home\/me\//.test(pic.data)
      && !/[ #%]/.test(pic.data.replace(/%[0-9A-F]{2}/g, "")) && pic.label === "shot 2026 #1%.png", pic);
check("picture() read back", JSON.stringify(fns.pictureFiles(pic.data)) === JSON.stringify([shot]), fns.pictureFiles(pic.data));
const two = fns.picture([shot, "/home/me/b.JPG"]);
check("picture(): several, one a line, counted in the label", two.data.split("\n").length === 2 && two.label === "2 pictures", two);
check("picture(): several read back", JSON.stringify(fns.pictureFiles(two.data)) === JSON.stringify([shot, "/home/me/b.JPG"]));
check("pictureType", fns.pictureType("/a/b.JPG") === "image/jpeg" && fns.pictureType("/a/b.png") === "image/png");
for (const no of ["", "/home/me/a.png", "file://host/home/me/a.png", "file:///home/me/a.png?x=1", "file:///home/me/../../etc/a.png",
                  "file:///home/me/notes.txt", "file:///home/me/a%0A.png", "file:///home/me/%E0%A4%A.png", "https://x/a.png",
                  "file:///home/me/a.png\nfile:///etc/passwd", Array(101).fill("file:///a.png").join("\n")])
    check(`not pictures: ${JSON.stringify(no.slice(0, 60))}`, fns.pictureFiles(no).length === 0, fns.pictureFiles(no));

// links from outside: only one http(s) or mailto link is opened
for (const ok of ["https://example.org/a?b=c", "http://example.org", "mailto:a@example.org", "  https://example.org  "])
    check(`webLink keeps ${JSON.stringify(ok)}`, fns.webLink(ok) === ok.trim(), fns.webLink(ok));
for (const no of ["file:///etc/passwd", "javascript:alert(1)", "steam://run/1", "/usr/share/applications/x.desktop",
                  "https://a.org b", "ftp://example.org", "", null, "data:text/html,x", "smb://host/share"])
    check(`webLink refuses ${JSON.stringify(no)}`, fns.webLink(no) === "", fns.webLink(no));

// every Share.accept in the pills and elements names only listed types
const fmt = src.slice(src.indexOf("formats: ({"), src.indexOf("questionInfo: ({"));
const listed = [...fmt.matchAll(/^\s*"([a-z][\w.+\/-]*)":\s*\{ what:/gm)].map(m => m[1]);   // Share.formats' keys
check("Share.formats lists the types", listed.length >= 6 && !listed.includes("leave-by"), listed);
const files = [];
(function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p); else if (p.endsWith(".qml")) files.push(p);
} })(path.join(root, "pills"));
files.push(...fs.readdirSync(path.join(root, "elements")).filter(f => f.endsWith(".qml")).map(f => path.join(root, "elements", f)));
for (const f of files) {
    const s = fs.readFileSync(f, "utf8");
    for (const m of s.matchAll(/Share\.accept\(\s*"([^"]+)"\s*,\s*\{\s*types:\s*\[([^\]]*)\]/g)) {
        const types = [...m[2].matchAll(/"([^"]+)"/g)].map(x => x[1]);
        const unknown = types.filter(t => !listed.includes(t));
        check(`${path.relative(root, f)}: ${m[1]} takes listed types`, !unknown.length, unknown);
    }
}

// a link clicked in shown text opens only after a check: Share.openLink, or a test of the url right there
// (a notification's or a mail's text is anyone's: file:, a desktop file, an app's own scheme)
for (const f of files) {
    const lines = fs.readFileSync(f, "utf8").split("\n");
    lines.forEach((line, i) => {
        if (/onLinkActivated/.test(line) && /Qt\.openUrlExternally/.test(line) && !/\.test\(/.test(line))
            check(`${path.relative(root, f)}:${i + 1}: a clicked link opened unchecked (use Share.openLink)`, false);
    });
}

console.log(`\n${bad ? bad + " failed" : "all passed"}`);
process.exit(bad ? 1 : 0);
